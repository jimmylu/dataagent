ARG RUNTIME=debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0
FROM ${RUNTIME}
COPY --chmod=0555 metric-server /usr/local/bin/metric-server
USER 65532:65532
RUN ["/usr/local/bin/metric-server", "--version"]
STOPSIGNAL SIGTERM
ENTRYPOINT ["/usr/local/bin/metric-server"]
