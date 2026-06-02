use std::{io::Read, sync::Arc};

use axum::{Router, extract::Multipart, http::StatusCode, routing::post};
use serde::{Deserialize, Serialize};
async fn shutdown_signal() {
	use futures::{future::FutureExt, pin_mut};
	use tokio::signal;
	let ctrl_c = async {
		signal::ctrl_c()
			.await
			.expect("failed to install Ctrl+C handler");
	}
	.fuse();

	#[cfg(unix)]
	let terminate = async {
		signal::unix::signal(signal::unix::SignalKind::terminate())
			.expect("failed to install signal handler")
			.recv()
			.await;
	}
	.fuse();
	#[cfg(not(unix))]
	let terminate = std::future::pending::<()>().fuse();
	pin_mut!(ctrl_c, terminate);
	futures::select! {
		_ = ctrl_c => {},
		_ = terminate => {},
	}
}
#[derive(Debug)]
pub struct Context {
	model: tract::Runnable,
}
const HTTP_ADDR: &'static str = "0.0.0.0:3080";
const MODEL_FILE: &'static str = "./assets/model.onnx";
const RUNTIME_NAME: &'static str = "default"; //default,gpu-or-cpu,cpu,gpu,metal,cuda
const API_KEY: &'static str = "DEMO_API_KEY";
#[tokio::main]
async fn main() {
	use tract::prelude::*;
	let mut model = Vec::new();
	std::fs::File::open(MODEL_FILE)
		.expect("open model failed")
		.read_to_end(&mut model)
		.expect("read model failed");
	let model = tract::onnx()
		.expect("load model failed")
		.load_buffer(&model)
		.expect("load model failed")
		.into_model()
		.expect("load model failed");
	let runtime = tract::runtime_for_name(RUNTIME_NAME).expect("init runtime failed");
	let model = runtime.prepare(model).expect("init runtime failed");
	let app = Router::new().route("/v1/detect", post(v1_detect));
	let app = app.layer(tower_http::limit::RequestBodyLimitLayer::new(
		10 * 1024 * 1024,
	)); //request body 10MB limit
	let app = app.layer(axum::extract::DefaultBodyLimit::disable());
	let ctx = Context { model };
	let listener = tokio::net::TcpListener::bind(HTTP_ADDR).await.unwrap();
	axum::serve(listener, app.with_state(Arc::new(ctx)))
		.with_graceful_shutdown(shutdown_signal())
		.await
		.unwrap();
}
#[derive(Debug, Serialize, Deserialize)]
struct V1Result {
	sensitive: bool,
	porn: bool,
}
async fn v1_detect(
	axum::extract::State(ctx): axum::extract::State<std::sync::Arc<Context>>,
	mut multipart: Multipart,
) -> Result<String, StatusCode> {
	let mut api_key = String::new();
	let mut image = Vec::new();
	while let Some(mut field) = multipart.next_field().await.unwrap() {
		let name = field.name().unwrap_or("").to_string();
		let file_name = field.file_name().map(str::to_string);
		let content_type = field.content_type().map(str::to_string);
		let mut data = Vec::new();
		while let Some(chunk) = field
			.chunk()
			.await
			.map_err(|_| StatusCode::PAYMENT_REQUIRED)?
		{
			data.extend_from_slice(&chunk);
		}
		let data_length = data.len();
		if name.as_str() == "apiKey" {
			if let Ok(data) = str::from_utf8(&data) {
				api_key.push_str(data);
				if api_key != API_KEY {
					return Err(StatusCode::FORBIDDEN); //403
				}
			}
		}
		if name.as_str() == "file" {
			if let Some(content_type) = &content_type {
				if content_type.starts_with("image/") {
					image = data;
				} else {
					return Err(StatusCode::UNSUPPORTED_MEDIA_TYPE); //415
				}
			} else {
				eprintln!("no content type");
				return Err(StatusCode::BAD_REQUEST); //400
			}
		}
		println!(
			"field={name:?}, file={file_name:?}, content_type={content_type:?}, {} bytes",
			data_length
		);
	}
	if api_key.as_str() != API_KEY {
		return Err(StatusCode::FORBIDDEN); //403
	}
	if image.len() < 1 {
		eprintln!("no file data");
		return Err(StatusCode::BAD_REQUEST); //400
	}
	match image::load_from_memory(&image) {
		Err(e) => {
			eprintln!("image load error {:?}", e);
			return Err(StatusCode::UNPROCESSABLE_ENTITY); //422
		}
		Ok(img) => {
			let rgba8 = img.into_rgba8();
			let rgba8 =
				image::imageops::resize(&rgba8, 224, 224, image::imageops::FilterType::Triangle);
			match detect(&ctx.model, rgba8) {
				Err(e) => {
					eprintln!("{:?}", e);
					return Err(StatusCode::INTERNAL_SERVER_ERROR); //500
				}
				Ok(v) => {
					let res = model_result(v);
					Ok(serde_json::to_string(&res).unwrap_or_default())
				}
			}
		}
	}
}
fn model_result(input: Vec<f32>) -> V1Result {
	let mut porn = false;
	let mut sensitive = false;
	for (idx, v) in input.into_iter().enumerate() {
		if idx == 4 {
			if v > 0.5 {
				sensitive = true;
			}
		}
		if idx == 1 || idx == 3 {
			if v > 0.75 {
				porn = true;
			}
		}
	}
	V1Result { sensitive, porn }
}
fn detect(
	model: &tract::Runnable,
	rgba: image::ImageBuffer<image::Rgba<u8>, Vec<u8>>,
) -> Result<Vec<f32>, Box<dyn std::error::Error>> {
	use tract::prelude::*;
	tract::impl_ndarray_interop!();
	let input = ndarray::Array4::from_shape_fn(
		(1, rgba.width() as usize, rgba.height() as usize, 3),
		|(_, y, x, c)| rgba[(x as _, y as _)][c] as f32 / 255.0,
	);
	let result = model.run([input.tract()?])?;

	let data = result[0].as_slice::<f32>()?;

	Ok(data
		.into_iter()
		.copied()
		.collect())
}
