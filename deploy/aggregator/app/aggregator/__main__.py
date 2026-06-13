#!/usr/bin/env python3
import uvicorn

from aggregator.config import Settings
from aggregator.main import create_app


def main() -> None:
    settings = Settings()
    app = create_app(settings)
    uvicorn.run(app, host=settings.host, port=settings.port, log_level="info")


if __name__ == "__main__":
    main()
