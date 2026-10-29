from __future__ import annotations

import logging
from contextlib import asynccontextmanager
from pathlib import Path

from fastapi import FastAPI, Request
from fastapi.responses import HTMLResponse
from fastapi.staticfiles import StaticFiles
from fastapi.templating import Jinja2Templates

from aggregator.api.admin_routes import admin_router
from aggregator.api.fleet_routes import ingest_router, router as fleet_router
from aggregator.api.routes import router as api_router
from aggregator.collector_loop import CollectorLoop
from aggregator.config import Settings, load_nodes
from aggregator.fleet_registry import FleetRegistry
from aggregator.persistence import PersistenceManager

logger = logging.getLogger(__name__)

BASE_DIR = Path(__file__).resolve().parent


@asynccontextmanager
async def lifespan(app: FastAPI):
    settings: Settings = app.state.settings
    persistence = PersistenceManager(settings)
    persistence.startup()
    app.state.persistence = persistence
    app.state.fleet_registry = FleetRegistry(persistence.db, settings)

    nodes = load_nodes(settings)
    collector = CollectorLoop(nodes, persistence)
    app.state.collector = collector
    await collector.start()

    yield

    await collector.stop()
    persistence.shutdown()


def create_app(settings: Settings | None = None) -> FastAPI:
    settings = settings or Settings()
    app = FastAPI(title="Power Aggregator", version="0.1.0", lifespan=lifespan)
    app.state.settings = settings

    templates = Jinja2Templates(directory=str(BASE_DIR / "templates"))
    static_dir = BASE_DIR / "static"
    if static_dir.exists():
        app.mount("/static", StaticFiles(directory=str(static_dir)), name="static")

    app.include_router(api_router)
    app.include_router(fleet_router)
    app.include_router(ingest_router)
    app.include_router(admin_router)

    @app.get("/", response_class=HTMLResponse)
    async def dashboard(request: Request):
        return templates.TemplateResponse(
            request,
            "dashboard.html",
        )

    return app


app = create_app()
