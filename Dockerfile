# Un'app AXL pronta da pubblicare. Scelta dell'app: --build-arg APP=...
FROM rust:1-slim-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY runtime runtime
COPY examples examples
RUN cargo build --release --locked -p axl-compiler

FROM node:22-bookworm-slim AS connectors
WORKDIR /connectors
COPY examples/connectors/package.json examples/connectors/package-lock.json ./
RUN npm ci --omit=dev --no-audit --no-fund

FROM node:22-bookworm-slim
ARG APP=examples/apps/negozio.axl
ENV APP=${APP} PORT=8080 NODE_ENV=production
WORKDIR /app
COPY --from=build /src/target/release/axl-compiler /usr/local/bin/axl-compiler
COPY examples examples
COPY --from=connectors /connectors/node_modules examples/connectors/node_modules
# Un'app che non rispetta le regole non diventa un'immagine.
RUN axl-compiler check "$APP" && mkdir build && chown node:node build
USER node
VOLUME /app/build
EXPOSE 8080
HEALTHCHECK --interval=15s --timeout=5s CMD ["node", "-e", "fetch(`http://127.0.0.1:${process.env.PORT}/salute`).then(r=>process.exit(r.ok?0:1),()=>process.exit(1))"]
CMD ["sh", "-c", "exec axl-compiler serve \"$APP\" \"0.0.0.0:$PORT\""]
