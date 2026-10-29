FROM python:3.12-slim as builder

WORKDIR /build
COPY pyproject.toml .
COPY aggregator/ ./aggregator/

RUN pip install --no-cache-dir --prefix=/install .

FROM python:3.12-slim

WORKDIR /app
COPY --from=builder /install /usr/local

RUN useradd -u 1000 -m -s /bin/bash warpt && \
    mkdir -p /data && \
    chown -R warpt:warpt /data

ENV AGGREGATOR_DATA_DIR=/data
ENV AGGREGATOR_HOST=0.0.0.0
ENV AGGREGATOR_PORT=8000

USER warpt
EXPOSE 8000

HEALTHCHECK --interval=15s --timeout=3s --start-period=5s --retries=3 \
  CMD python3 -c "import urllib.request; urllib.request.urlopen('http://127.0.0.1:8000/api/v1/healthz')" || exit 1

CMD ["warpt-aggregator"]
