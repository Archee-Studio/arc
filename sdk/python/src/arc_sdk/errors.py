from __future__ import annotations

from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from arc_sdk.models import CheckUnit


class ArcError(Exception):
    pass


class ArcBinaryNotFoundError(ArcError):
    pass


class ArcBackendUnavailableError(ArcError):
    pass


class ArcUsageError(ArcError):
    def __init__(self, message: str, exit_code: int = 2, raw: str = "") -> None:
        super().__init__(message)
        self.exit_code = exit_code
        self.raw = raw


class ArcCheckError(ArcError):
    def __init__(
        self,
        message: str,
        exit_code: int = 1,
        units: tuple[CheckUnit, ...] = (),
        raw: str = "",
    ) -> None:
        super().__init__(message)
        self.exit_code = exit_code
        self.units = units
        self.raw = raw
