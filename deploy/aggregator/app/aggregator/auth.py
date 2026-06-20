from __future__ import annotations

from fastapi import Depends, HTTPException, Request, status


def optional_bearer_auth(request: Request) -> None:
    settings = request.app.state.settings
    token = settings.api_token
    if not token:
        return
    protect_dashboard = settings.protect_dashboard
    path = request.url.path
    if path == "/" and not protect_dashboard:
        return
    if path.startswith("/api/v1/public"):
        return
    if not path.startswith("/api/v1"):
        return
    auth = request.headers.get("Authorization", "")
    if auth != f"Bearer {token}":
        raise HTTPException(
            status_code=status.HTTP_401_UNAUTHORIZED,
            detail="Invalid or missing token",
            headers={"WWW-Authenticate": "Bearer"},
        )


AuthDep = Depends(optional_bearer_auth)
