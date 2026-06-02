FROM public.ecr.aws/docker/library/rust:latest as build_app
RUN apt-get update && apt-get install -y clang musl-dev pkg-config git mold
ENV MUSL_NAME="x86_64-linux-musl"
RUN mkdir /musl && curl -sSL https://github.com/userdocs/qbt-musl-cross-make/releases/download/2604/x86_64-${MUSL_NAME}.tar.xz | xz -d | tar -xf - -C /musl
ARG UID="1000"
ARG GID="1000"
RUN groupadd -g "${GID}" nsfw && useradd -l -u "${UID}" -g "${GID}" -m -d /nsfw nsfw
WORKDIR /nsfw/
USER nsfw
ENV CARGO_HOME=/var/cache/cargo
ENV PATH="/musl/${MUSL_NAME}/bin:${PATH}"
ENV CC=x86_64-linux-musl-gcc
ENV CXX=x86_64-linux-musl-g++
ENV AR=x86_64-linux-musl-ar
ENV RUSTFLAGS="-C target-cpu=x86-64-v3 -C linker=${CC} -C link-arg=-fuse-ld=mold"
ENV PKG_CONFIG_SYSROOT_DIR="/musl/${MUSL_NAME}/"
ENV RUST_TARGET="x86_64-unknown-linux-musl"
ENV BINDGEN_EXTRA_CLANG_ARGS="--sysroot ${PKG_CONFIG_SYSROOT_DIR}/x86_64-linux-musl"
ENV CARGO_BUILD_TARGET=${RUST_TARGET}
CMD ["bash"]
