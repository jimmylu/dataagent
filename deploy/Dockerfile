ARG RUNTIME=debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0
FROM ${RUNTIME}
COPY --chmod=0555 target/x86_64-unknown-linux-gnu/release/metric-server /usr/local/bin/metric-server
COPY --chmod=0444 LICENSE THIRD_PARTY_LICENSES.md /usr/share/licenses/metric/
# COPY --chmod 也会作用在新建的目录上，这里把目录改回可进入。
RUN chmod 0555 /usr/share/licenses /usr/share/licenses/metric
USER 65532:65532
RUN ["/usr/local/bin/metric-server", "--version"]
STOPSIGNAL SIGTERM
ENTRYPOINT ["/usr/local/bin/metric-server"]
