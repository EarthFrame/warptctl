FROM python:3.12-slim

WORKDIR /app

COPY pyproject.toml .
COPY aggregator/ ./aggregator/

RUN pip install --no-cache-dir .

ENV AGGREGATOR_DATA_DIR=/data
ENV AGGREGATOR_NODES_CONFIG=/config/nodes.yaml
ENV AGGREGATOR_HOST=0.0.0.0
ENV AGGREGATOR_PORT=8000

EXPOSE 8000

CMD ["python", "-m", "aggregator"]
