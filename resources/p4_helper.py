#!/usr/bin/env python3
"""
Shared self-contained Perforce runtime helper for XYY_Win_Helper Python backends.

1. Resolves bundled `bin/p4.exe` (or `p4`) or system Perforce install (`C:\\Program Files\\Perforce\\p4.exe`).
2. Reads credentials from explicit args -> process env -> Helper JSON config (`%APPDATA%\\XYY_Win_Helper\\config.json`).
3. Isolates `P4TICKETS` inside AppData when a password is configured and auto-runs `p4 login` on auth failure.
4. Suppresses console windows (`CREATE_NO_WINDOW`) and enforces UTF-8 stdio on Windows.
"""
from __future__ import annotations

import json
import os
import re
import shutil
import subprocess
import sys
from typing import Any, Optional

IS_WINDOWS = sys.platform == "win32"
CREATE_NO_WINDOW: int = getattr(subprocess, "CREATE_NO_WINDOW", 0x08000000) if IS_WINDOWS else 0
DETACHED_FLAGS: int = (
    (getattr(subprocess, "DETACHED_PROCESS", 0x00000008) | getattr(subprocess, "CREATE_NEW_PROCESS_GROUP", 0x00000200))
    if IS_WINDOWS
    else 0
)


def get_app_data_dir() -> str:
    if IS_WINDOWS:
        base = os.environ.get("APPDATA") or os.path.expanduser("~")
        return os.path.join(base, "XYY_Win_Helper")
    return os.path.expanduser("~/.config/XYY_Win_Helper")


def get_local_data_dir() -> str:
    if IS_WINDOWS:
        base = os.environ.get("LOCALAPPDATA") or os.environ.get("APPDATA") or os.path.expanduser("~")
        return os.path.join(base, "XYY_Win_Helper")
    return os.path.expanduser("~/.local/share/XYY_Win_Helper")


def ensure_utf8_stdio() -> None:
    """Force UTF-8 stdin/stdout/stderr on Windows (avoids GBK/CP936 mojibake)."""
    for stream in (sys.stdin, sys.stdout, sys.stderr):
        try:
            if hasattr(stream, "reconfigure"):
                stream.reconfigure(encoding="utf-8", errors="replace")
        except Exception:
            pass


def subproc_kwargs(extra: Optional[dict[str, Any]] = None) -> dict[str, Any]:
    kw: dict[str, Any] = dict(extra) if extra else {}
    if IS_WINDOWS and "creationflags" not in kw:
        kw["creationflags"] = CREATE_NO_WINDOW
    return kw


APP_SUPPORT_DIR = get_app_data_dir()
ISOLATED_TICKETS_PATH = os.path.join(APP_SUPPORT_DIR, "p4tickets")
HELPER_CONFIG_PATH = os.path.join(APP_SUPPORT_DIR, "config.json")

SYSTEM_P4_PATHS = (
    (
        r"C:\Program Files\Perforce\p4.exe",
        r"C:\Program Files (x86)\Perforce\p4.exe",
    )
    if IS_WINDOWS
    else (
        "/usr/local/bin/p4",
        "/opt/homebrew/bin/p4",
        "/usr/bin/p4",
    )
)

_AUTH_ERROR_MARKERS = (
    "your session has expired",
    "please login again",
    "perforce password (p4passwd) invalid or unset",
    "password not allowed at this server security level",
    "password invalid",
    "must login",
)


def _is_executable(path: Optional[str]) -> bool:
    if not path or not os.path.isfile(path):
        return False
    if IS_WINDOWS:
        return True
    return os.access(path, os.X_OK)


def load_helper_config() -> dict[str, Any]:
    if not os.path.isfile(HELPER_CONFIG_PATH):
        return {}
    try:
        with open(HELPER_CONFIG_PATH, "r", encoding="utf-8") as f:
            data = json.load(f)
        return data if isinstance(data, dict) else {}
    except Exception:
        return {}


def load_helper_p4_prefs() -> dict[str, str]:
    """Read Helper's saved Perforce settings from its JSON config."""
    data = load_helper_config()
    if not data:
        return {}
    return {
        "binary": str(data.get("p4_binary") or data.get("xyy.p4Binary") or "").strip(),
        "port": str(data.get("p4_port") or data.get("xyy.p4Port") or "").strip(),
        "client": str(data.get("p4_client") or data.get("xyy.p4Client") or "").strip(),
        "user": str(data.get("p4_user") or data.get("xyy.p4User") or "").strip(),
        "password": str(data.get("p4_password") or data.get("xyy.p4Password") or "").strip(),
    }


def find_bundled_p4() -> Optional[str]:
    """Locate bundled `p4.exe` (or `p4`) next to resources/bin or AppData/bin."""
    here = os.path.dirname(os.path.abspath(__file__))
    exe_name = "p4.exe" if IS_WINDOWS else "p4"
    candidates = (
        os.path.join(here, "bin", exe_name),
        os.path.join(os.path.dirname(here), "bin", exe_name),
        os.path.join(APP_SUPPORT_DIR, "bin", exe_name),
    )
    for cand in candidates:
        if _is_executable(cand):
            return cand
    return None


def find_p4_binary(preferred: Optional[str] = None) -> str:
    """Resolve `p4` binary: explicit override -> bundled -> system install -> PATH."""
    prefs = load_helper_p4_prefs()
    configured = (
        (preferred or "").strip()
        or (os.environ.get("XYY_P4_BINARY") or "").strip()
        or prefs.get("binary", "")
    )
    norm_sys = {os.path.normcase(os.path.normpath(p)) for p in SYSTEM_P4_PATHS}

    if configured and os.path.normcase(os.path.normpath(configured)) not in norm_sys and _is_executable(configured):
        return configured

    bundled = find_bundled_p4()
    if bundled:
        return bundled

    if _is_executable(configured):
        return configured

    which_candidates = [shutil.which("p4.exe"), shutil.which("p4")] if IS_WINDOWS else [shutil.which("p4")]
    for cand in (*SYSTEM_P4_PATHS, *which_candidates):
        if _is_executable(cand):
            return cand  # type: ignore[return-value]
    return "p4.exe" if IS_WINDOWS else "p4"


def resolve_p4_config(
    port: Optional[str] = None,
    user: Optional[str] = None,
    client: Optional[str] = None,
    password: Optional[str] = None,
    binary: Optional[str] = None,
) -> dict[str, str]:
    """Merge explicit args > process env > Helper JSON config."""
    prefs = load_helper_p4_prefs()
    resolved_port = (port or "").strip() or (os.environ.get("P4PORT") or "").strip() or prefs.get("port", "")
    resolved_user = (user or "").strip() or (os.environ.get("P4USER") or "").strip() or prefs.get("user", "")
    resolved_client = (client or "").strip() or (os.environ.get("P4CLIENT") or "").strip() or prefs.get("client", "")
    resolved_password = (password or "").strip() or (os.environ.get("P4PASSWD") or "").strip() or prefs.get("password", "")
    resolved_binary = find_p4_binary(binary)
    return {
        "binary": resolved_binary,
        "port": resolved_port,
        "user": resolved_user,
        "client": resolved_client,
        "password": resolved_password,
    }


def build_p4_env(
    base_env: Optional[dict[str, str]] = None,
    port: str = "",
    user: str = "",
    client: str = "",
    password: str = "",
    binary: str = "",
) -> dict[str, str]:
    """Build subprocess env with Helper P4 credentials and isolated P4TICKETS when password is set."""
    env = dict(base_env) if base_env is not None else os.environ.copy()
    home = os.path.expanduser("~")
    env.setdefault("HOME", home)
    env.setdefault("P4CHARSET", "utf8")
    env.setdefault("PYTHONUTF8", "1")
    if not IS_WINDOWS:
        env.setdefault("LANG", "en_US.UTF-8")
        env.setdefault("LC_ALL", "en_US.UTF-8")

    extra_bins: list[str] = []
    if binary and os.path.isfile(binary):
        extra_bins.append(os.path.dirname(os.path.abspath(binary)))
    bundled = find_bundled_p4()
    if bundled:
        extra_bins.append(os.path.dirname(os.path.abspath(bundled)))
    if IS_WINDOWS:
        extra_bins.extend([
            r"C:\Program Files\Perforce",
            r"C:\Program Files (x86)\Perforce",
        ])
    else:
        extra_bins.extend([
            os.path.join(home, ".local", "bin"),
            "/opt/homebrew/bin",
            "/usr/local/bin",
            "/usr/bin",
            "/bin",
        ])

    sep = os.pathsep
    old_parts = [p for p in env.get("PATH", "").split(sep) if p]
    merged: list[str] = []
    seen_norm: set[str] = set()
    for p in extra_bins + old_parts:
        if not p:
            continue
        k = os.path.normcase(p)
        if k not in seen_norm:
            seen_norm.add(k)
            merged.append(p)
    env["PATH"] = sep.join(merged)

    if binary:
        env["XYY_P4_BINARY"] = binary
    if port:
        env["P4PORT"] = port
    if user:
        env["P4USER"] = user
    if client:
        env["P4CLIENT"] = client
    if password:
        env["P4PASSWD"] = password
        try:
            os.makedirs(APP_SUPPORT_DIR, exist_ok=True)
        except OSError:
            pass
        env["P4TICKETS"] = ISOLATED_TICKETS_PATH
    return env


def global_p4_flags(port: str = "", user: str = "", client: str = "") -> list[str]:
    flags = ["-C", "utf8"]
    if port:
        flags.extend(["-p", port])
    if user:
        flags.extend(["-u", user])
    if client:
        flags.extend(["-c", client])
    return flags


# ---------------------------------------------------------------------------
# Perforce special-character path codec (%, @, #, *)
#
# Perforce conventions:
#   - Depot paths returned by `p4` (`depotFile`, warning messages) are ALREADY
#     wildcard-escaped (%40, %23, %25, %2A). Re-escaping them causes double
#     escaping (%40 -> %2540) and `no such file(s).` errors!
#   - Local filesystem paths (`clientFile`, `path` from `where`, local clobber
#     paths) are LITERAL unescaped paths (@, #, %, *). Passing them unescaped
#     to `p4 edit/delete/sync/fstat/revert` breaks revision/wildcard parsing.
#   - Exception: `p4 add -f` expects LITERAL unescaped local paths.
# ---------------------------------------------------------------------------

_P4_REV_SUFFIX_RE = re.compile(r"#(?:\d+|none|head)$", re.IGNORECASE)
_P4_UNESCAPE_RE = re.compile(r"%(25|40|23|2[aA])")
_P4_UNESCAPE_MAP = {
    "25": "%",
    "40": "@",
    "23": "#",
    "2a": "*",
    "2A": "*",
}
_P4_ESCAPE_MAP = {
    "%": "%25",
    "@": "%40",
    "#": "%23",
    "*": "%2A",
}
# Matches an existing valid P4 escape token OR a single raw special char to escape.
_P4_DEPOT_SAFE_RE = re.compile(r"%(?:25|40|23|2[aA])|([%@#\*])")


def strip_p4_rev(path: str) -> str:
    """Strip trailing Perforce revision suffix (#123, #head, #none)."""
    return _P4_REV_SUFFIX_RE.sub("", (path or "").strip())


def escape_p4_path(raw_path: str) -> str:
    """Escape a LITERAL (unescaped) local or display path into Perforce wildcard syntax once."""
    return (
        (raw_path or "")
        .replace("%", "%25")
        .replace("#", "%23")
        .replace("@", "%40")
        .replace("*", "%2A")
    )


def unescape_p4_path(p4_path: str) -> str:
    """Single-pass lossless unescape from Perforce depot syntax (%40/%23/%2A/%25) to literal path."""
    if not p4_path or "%" not in p4_path:
        return p4_path or ""
    return _P4_UNESCAPE_RE.sub(lambda m: _P4_UNESCAPE_MAP[m.group(1)], p4_path)


def to_p4_file_arg(path: str, *, is_depot_escaped: Optional[bool] = None) -> str:
    """
    Convert a depot or local path into a safe single-escaped Perforce file argument.

    - Strips trailing revision specifier (#rev/#head/#none) from depot paths only.
    - If `is_depot_escaped=False`, always escapes literal wildcards once.
    - If `is_depot_escaped=True` or auto-detected (`//...`), preserves existing valid
      P4 escape sequences (%25/%40/%23/%2A) without double-escaping while still
      escaping any stray raw @, #, *, or bare %.
    """
    raw = path or ""
    treat_as_depot = is_depot_escaped if is_depot_escaped is not None else raw.startswith("//")
    if not treat_as_depot:
        return escape_p4_path(raw)
    cleaned = strip_p4_rev(raw)
    if not cleaned:
        return ""
    return _P4_DEPOT_SAFE_RE.sub(
        lambda m: _P4_ESCAPE_MAP[m.group(1)] if m.group(1) else m.group(0),
        cleaned,
    )


def depot_to_stream_relative(depot_file: str, stream_root: str, *, unescape: bool = True) -> str:
    """Convert a P4 depot path to stream-relative display/rule path (`/client/...`)."""
    dp = strip_p4_rev(depot_file)
    if stream_root and dp.lower().startswith(stream_root.rstrip("/").lower() + "/"):
        rel = "/" + dp[len(stream_root.rstrip("/")) + 1 :]
    else:
        rel = dp
    return unescape_p4_path(rel) if unescape else rel


def depot_to_local_path(depot_file: str, client_root: str, stream_root: str) -> str:
    """Map a P4-escaped depot path to a literal unescaped local filesystem path."""
    if not depot_file or not client_root:
        return ""
    rel = depot_to_stream_relative(depot_file, stream_root, unescape=True)
    if rel.startswith("/") and not rel.startswith("//"):
        # Normalize separators for Windows file operations.
        return os.path.normpath(os.path.join(client_root, *rel.lstrip("/").split("/")))
    return ""


def local_to_depot_path(client_file: str, client_root: str, stream_root: str) -> str:
    """Map a literal unescaped local filesystem path to a canonical P4-escaped depot path."""
    if not client_file or not client_root or not stream_root:
        return ""
    norm_root = os.path.normpath(client_root)
    norm_cf = os.path.normpath(client_file)
    # Windows paths are case-insensitive and may use either slash; commonpath
    # also handles drive roots and rejects paths on another drive/share.
    try:
        if os.path.normcase(os.path.commonpath([norm_root, norm_cf])) != os.path.normcase(norm_root):
            return ""
        rel = os.path.relpath(norm_cf, norm_root)
    except ValueError:
        return ""
    if rel == ".":
        return stream_root.rstrip("/")
    return stream_root.rstrip("/") + "/" + escape_p4_path(rel.replace(os.sep, "/"))


def is_p4_auth_error(text: str) -> bool:
    low = (text or "").lower()
    return any(marker in low for marker in _AUTH_ERROR_MARKERS)


def try_auto_login(
    binary: str,
    env: dict[str, str],
    port: str = "",
    user: str = "",
    password: str = "",
    workspace: str = "",
) -> tuple[bool, str]:
    """Mint a ticket into Helper's isolated P4TICKETS using configured password (needed for security>=3)."""
    if not password:
        return False, "未配置 P4 密码"
    cmd = [binary, "-C", "utf8"]
    if port:
        cmd.extend(["-p", port])
    if user:
        cmd.extend(["-u", user])
    cmd.append("login")
    login_env = dict(env)
    login_env.pop("P4PASSWD", None)
    try:
        os.makedirs(APP_SUPPORT_DIR, exist_ok=True)
        login_env["P4TICKETS"] = ISOLATED_TICKETS_PATH
        proc = subprocess.run(
            cmd,
            cwd=workspace if workspace and os.path.isdir(workspace) else None,
            env=login_env,
            input=(password + "\n").encode("utf-8"),
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            timeout=15,
            **subproc_kwargs(),
        )
        if os.path.isfile(ISOLATED_TICKETS_PATH):
            try:
                os.chmod(ISOLATED_TICKETS_PATH, 0o600)
            except OSError:
                pass
        if proc.returncode == 0:
            return True, ""
        err = (proc.stderr or proc.stdout).decode("utf-8", errors="replace").strip()
        return False, err or f"p4 login exit={proc.returncode}"
    except Exception as exc:
        return False, str(exc)
