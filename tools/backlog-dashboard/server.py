#!/usr/bin/env python3
"""Local backlog dashboard for flex-odbc.

Reads the local task queue (.local/queue/tasks.json) and the canonical
tracking item store view (docs/tracking/items.csv); serves a live single-page
dashboard on localhost.

Stdlib only (Python 3.10+). Manual priority/category/notes overrides are
stored in .local/queue/backlog-meta.json; source files are never modified.

Usage:
    python tools/backlog-dashboard/server.py --open
"""

from __future__ import annotations

import argparse
import csv
import datetime as dt
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import threading
import time
import webbrowser
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import urlparse

sys.path.insert(0, str(Path(__file__).resolve().parent))
import backlog_scan  # noqa: E402 - sibling module

GITHUB_BLOB = "https://github.com/flex-connect/flex-odbc/blob/main/"
GITHUB_PR = "https://github.com/flex-connect/flex-odbc/pull/"


def _pr_url(pr: object) -> str:
    """Return a PR URL from a stored pr value (full URL or bare number)."""
    text = str(pr or "").strip()
    if not text:
        return ""
    if text.startswith(("http://", "https://")):
        return text
    return f"{GITHUB_PR}{text.lstrip('#')}"

PRIORITIES = ("P0", "P1", "P2", "P3")
SOURCE_ORDER = ("queue", "tracking")

VERBOSE = False

_cache_lock = threading.Lock()
_cache: dict[str, tuple[object, object]] = {}


def _find_primary_root() -> Path:
    """Return the checkout that owns .local/queue (the primary checkout).

    The tool may live in a linked worktree, where .local/ is absent; the
    queue and the tracking item store live in the primary checkout.
    """
    here = Path(__file__).resolve().parents[2]
    if (here / ".local" / "queue" / "tasks.json").exists():
        return here
    try:
        proc = subprocess.run(
            ["git", "rev-parse", "--git-common-dir"],
            cwd=str(here),
            capture_output=True,
            text=True,
            timeout=10,
        )
        if proc.returncode == 0 and proc.stdout.strip():
            common = Path(proc.stdout.strip())
            if not common.is_absolute():
                common = (here / common).resolve()
            candidate = common.parent
            if (candidate / ".local" / "queue").exists() or (
                candidate / "docs" / "tracking" / "items.csv"
            ).exists():
                return candidate
    except Exception:  # noqa: BLE001 - fall back to the script's checkout
        pass
    return here


TOOL_ROOT = Path(__file__).resolve().parents[2]
ROOT = _find_primary_root()
QUEUE_DIR = ROOT / ".local" / "queue"
TASKS_PATH = QUEUE_DIR / "tasks.json"
TRACKING_CSV_PATH = ROOT / "docs" / "tracking" / "items.csv"
ROADMAP_PATH = ROOT / "docs" / "roadmap.md"
META_PATH = QUEUE_DIR / "backlog-meta.json"
SCAN_REPORT_PATH = QUEUE_DIR / "backlog-scan.json"
GROOM_STATUS_PATH = QUEUE_DIR / "backlog-groom-status.json"
GROOM_LOG_PATH = QUEUE_DIR / "backlog-groom.log"
GROOM_OUT_PATH = QUEUE_DIR / "backlog-groom.out"
GROOM_SCRIPT = TOOL_ROOT / "scripts" / "backlog-audit.ps1"
INDEX_PATH = Path(__file__).resolve().parent / "index.html"


def _set_root(root: Path) -> None:
    """Point every data path at another checkout (used by --root and tests)."""
    global ROOT, QUEUE_DIR, TASKS_PATH, TRACKING_CSV_PATH
    global ROADMAP_PATH, META_PATH, SCAN_REPORT_PATH
    global GROOM_STATUS_PATH, GROOM_LOG_PATH, GROOM_OUT_PATH
    ROOT = root
    QUEUE_DIR = ROOT / ".local" / "queue"
    TASKS_PATH = QUEUE_DIR / "tasks.json"
    TRACKING_CSV_PATH = ROOT / "docs" / "tracking" / "items.csv"
    ROADMAP_PATH = ROOT / "docs" / "roadmap.md"
    META_PATH = QUEUE_DIR / "backlog-meta.json"
    SCAN_REPORT_PATH = QUEUE_DIR / "backlog-scan.json"
    GROOM_STATUS_PATH = QUEUE_DIR / "backlog-groom-status.json"
    GROOM_LOG_PATH = QUEUE_DIR / "backlog-groom.log"
    GROOM_OUT_PATH = QUEUE_DIR / "backlog-groom.out"
    with _cache_lock:
        _cache.clear()
    with _issues_lock:
        _issues_cache.update(at=0.0, data=[], error=None)


def _stamp(path: Path):
    try:
        st = path.stat()
        return (st.st_mtime_ns, st.st_size)
    except OSError:
        return None


def _cache_get(key: str, stamp):
    with _cache_lock:
        entry = _cache.get(key)
        if entry is not None and entry[0] == stamp:
            return entry[1]
    return None


def _cache_put(key: str, stamp, value) -> None:
    with _cache_lock:
        _cache[key] = (stamp, value)


def _now() -> dt.datetime:
    return dt.datetime.now(dt.timezone.utc)


def _is_loopback_origin(origin: str) -> bool:
    try:
        host = (urlparse(origin).hostname or "").lower()
    except Exception:  # noqa: BLE001
        return False
    return host in ("127.0.0.1", "localhost", "::1")


def _parse_iso(value):
    if not value or not isinstance(value, str):
        return None
    try:
        text = value.strip()
        if text.endswith("Z"):
            text = text[:-1] + "+00:00"
        parsed = dt.datetime.fromisoformat(text)
        if parsed.tzinfo is None:
            parsed = parsed.replace(tzinfo=dt.timezone.utc)
        return parsed
    except ValueError:
        return None


def _age_days(value, now: dt.datetime):
    parsed = _parse_iso(value)
    if parsed is None:
        return None
    return round(max(0.0, (now - parsed).total_seconds() / 86400.0), 1)


# --------------------------------------------------------------------------
# Sources
# --------------------------------------------------------------------------


def load_tasks():
    stamp = _stamp(TASKS_PATH)
    if stamp is None:
        return {"tasks": [], "updated_at": None, "error": "tasks.json not found"}
    cached = _cache_get("tasks", stamp)
    if cached is not None:
        return cached
    result = backlog_scan.load_tasks(TASKS_PATH)
    _cache_put("tasks", stamp, result)
    return result


_TRACKING_TERMINAL_STATES = {"resolved", "wontfix"}
_PRIORITY_FROM_LABEL = {"high": "P1", "medium": "P2", "low": "P3"}
_TRACKING_STATUS_GROUP = {
    "open": "open",
    "pending": "open",
    "doing": "open",
    "deferred": "deferred",
    "blocked": "open",
    "disputed": "open",
    "accepted": "open",
}


def load_tracking():
    stamp = _stamp(TRACKING_CSV_PATH)
    if stamp is None:
        return {"items": [], "error": "docs/tracking/items.csv not found"}
    cached = _cache_get("tracking", stamp)
    if cached is not None:
        return cached
    try:
        with TRACKING_CSV_PATH.open("r", encoding="utf-8", newline="") as handle:
            rows = list(csv.DictReader(handle))
        items = []
        for row in rows:
            item_id = (row.get("id") or "").strip()
            if not item_id:
                continue
            items.append({key: (value or "").strip() for key, value in row.items() if key})
        result = {"items": items, "error": None}
    except Exception as exc:  # noqa: BLE001 - surface a corrupt CSV in the banner
        result = {"items": [], "error": str(exc)}
    _cache_put("tracking", stamp, result)
    return result


def _priority_from_label(value: str) -> str:
    return _PRIORITY_FROM_LABEL.get((value or "").strip().lower(), "P2")


def _tracking_status_group(state: str) -> str:
    return _TRACKING_STATUS_GROUP.get((state or "").strip().lower(), "other")


def _tracking_task_ids(raw: str) -> list[str]:
    ids = []
    for token in re.split(r"[,\s]+", raw or ""):
        token = token.strip().strip("`.,;")
        if token:
            ids.append(token)
    return ids


# --------------------------------------------------------------------------
# Reconciliation helpers shared with backlog_scan.py
# --------------------------------------------------------------------------

_issue_covered_by_task = backlog_scan._issue_covered_by_task

_issues_lock = threading.Lock()
_issues_cache = {"at": 0.0, "data": [], "error": None}


def load_issues(ttl: float = 60.0):
    with _issues_lock:
        if _issues_cache["at"] and time.time() - _issues_cache["at"] < ttl:
            return _issues_cache["data"], _issues_cache["error"]
    try:
        proc = subprocess.run(
            [
                "gh",
                "issue",
                "list",
                "--state",
                "open",
                "--limit",
                "200",
                "--json",
                "number,title,labels,createdAt,updatedAt,url,body,assignees,milestone",
            ],
            cwd=str(ROOT),
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=20,
        )
        if proc.returncode != 0:
            detail = (proc.stderr or proc.stdout or "gh failed").strip()
            raise RuntimeError(detail.splitlines()[0][:200] if detail else "gh failed")
        data = json.loads(proc.stdout or "[]")
        if not isinstance(data, list):
            data = []
        error = None
    except Exception as exc:  # noqa: BLE001 - gh is optional
        data = []
        error = str(exc)[:200]
    with _issues_lock:
        _issues_cache.update(at=time.time(), data=data, error=error)
    return data, error


# --------------------------------------------------------------------------
# Deterministic backlog scan (read-only; writes only the local report)
# --------------------------------------------------------------------------


def scan_backlog() -> dict:
    """Run the deterministic reconciliation scan and write the local report."""
    issues, issue_error = load_issues()
    return backlog_scan.scan_backlog(
        ROOT,
        TASKS_PATH,
        SCAN_REPORT_PATH,
        base_ref="origin/main",
        include_issues=True,
        issues=issues,
        issue_error=issue_error,
    )

# --------------------------------------------------------------------------
# Meta overlay
# --------------------------------------------------------------------------

_meta_lock = threading.Lock()


def load_meta():
    try:
        data = json.loads(META_PATH.read_text(encoding="utf-8"))
        if isinstance(data, dict) and isinstance(data.get("items"), dict):
            return data
    except FileNotFoundError:
        pass
    except Exception:  # noqa: BLE001 - a corrupt overlay must not break the view
        pass
    return {"version": 1, "updated_at": None, "items": {}}


def _save_meta(data) -> None:
    META_PATH.parent.mkdir(parents=True, exist_ok=True)
    data["version"] = 1
    data["updated_at"] = _now().isoformat().replace("+00:00", "Z")
    tmp = META_PATH.with_suffix(".json.tmp")
    tmp.write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    os.replace(tmp, META_PATH)


def update_meta(patch: dict):
    key = patch.get("key")
    if not isinstance(key, str) or not key:
        raise ValueError("key is required")
    with _meta_lock:
        data = load_meta()
        items = data.setdefault("items", {})
        entry = dict(items.get(key) or {})
        if "priority" in patch:
            value = patch["priority"]
            if value in PRIORITIES:
                entry["priority"] = value
            else:
                entry.pop("priority", None)
        if "category" in patch:
            value = patch["category"]
            if isinstance(value, str) and value.strip():
                entry["category"] = value.strip()
            else:
                entry.pop("category", None)
        if "notes" in patch:
            value = patch["notes"]
            if isinstance(value, str) and value.strip():
                entry["notes"] = value.strip()
            else:
                entry.pop("notes", None)
        if "dismissed" in patch:
            if patch["dismissed"]:
                entry["dismissed"] = True
            else:
                entry.pop("dismissed", None)
        if entry:
            items[key] = entry
        else:
            items.pop(key, None)
        _save_meta(data)
        return data


# --------------------------------------------------------------------------
# Backlog assembly
# --------------------------------------------------------------------------


def auto_priority(item: dict) -> str:
    source = item["source"]
    if source == "queue":
        return _priority_from_label(item.get("task_priority") or "")
    if source == "tracking":
        return _priority_from_label(item.get("tracking_priority") or "")
    return "P2"


_PRIORITY_LABEL_RANK = {"high": 0, "medium": 1, "low": 2}


def _highest_priority_label(labels) -> str:
    best = ""
    for label in labels:
        text = (label or "").strip().lower()
        if text not in _PRIORITY_LABEL_RANK:
            continue
        if not best or _PRIORITY_LABEL_RANK[text] < _PRIORITY_LABEL_RANK[best]:
            best = text
    return best


def _queue_in_band_retry(task: dict) -> bool:
    """A pending task with attempts left after a failed attempt: the runner
    will claim it again, so it is still in the fixing loop, not waiting for a
    first run or an out-of-band requeue (which resets attempts to 0)."""
    return (task.get("status") or "pending") == "pending" and int(task.get("attempts") or 0) > 0


def _queue_group(task: dict) -> str:
    """Dashboard status group. Only an explicit queue `blocked` status counts
    as blocked; a pending task waiting on a dependency is still pending."""
    status = task.get("status") or "pending"
    if status == "claimed":
        return "fixing"
    if status == "blocked":
        return "blocked"
    if _queue_in_band_retry(task):
        return "fixing"
    return "pending"


def _queue_status_label(task: dict) -> str:
    status = task.get("status") or "pending"
    stage = task.get("stage")
    if status == "claimed":
        return f"Fixing · {stage}" if stage else "Fixing"
    if status == "pending":
        if _queue_in_band_retry(task):
            return "Fixing · retry"
        # attempts == 0: a new task or an out-of-band requeue (operator or
        # triage). The default new stage is noise; other stages name the
        # requeue point.
        return f"Pending · {stage}" if stage and stage != "new" else "Pending"
    if status == "blocked":
        return f"Blocked · {stage}" if stage else "Blocked"
    return status


def _tracking_detail_path(row: dict) -> str:
    date_text = row.get("date") or ""
    month = date_text[:7] if len(date_text) >= 7 else ""
    return (
        f"docs/tracking/items/{month}/{row['id']}.md"
        if month
        else "docs/tracking/items.csv"
    )


def build_backlog() -> dict:
    now = _now()
    tasks_data = load_tasks()
    tasks = [t for t in tasks_data["tasks"] if isinstance(t, dict) and t.get("id")]
    all_ids = {t["id"] for t in tasks}
    status_by_id = {t["id"]: t.get("status") for t in tasks}
    done_ids = {tid for tid, status in status_by_id.items() if status == "done"}
    open_tasks = [t for t in tasks if t.get("status") != "done"]
    open_task_by_id = {t["id"]: t for t in open_tasks}
    meta = load_meta()
    meta_items = meta.get("items") or {}

    tracking = load_tracking()
    tracking_priority_by_task: dict[str, str] = {}
    tracking_priority_by_id: dict[str, str] = {}
    tracking_by_id: dict[str, dict] = {}
    for row in tracking["items"]:
        priority = row.get("priority") or ""
        item_id = (row.get("id") or "").strip()
        if not item_id:
            continue
        tracking_priority_by_id[item_id.lower()] = priority
        for task_id in _tracking_task_ids(row.get("task") or ""):
            tracking_priority_by_task[task_id] = priority
        state = (row.get("state") or "").strip().lower()
        if state not in _TRACKING_TERMINAL_STATES:
            tracking_by_id[item_id] = row

    def queue_task_priority(task_id: str) -> str:
        if task_id in tracking_priority_by_task:
            return tracking_priority_by_task[task_id]
        lowered = f"-{task_id.lower()}-"
        for tracking_id, priority in tracking_priority_by_id.items():
            if f"-{tracking_id}-" in lowered:
                return priority
        return ""

    # A queue task's id is its tracking item id. Older tasks may still carry a
    # synthetic id linked from the item's `task` column; merge those too so the
    # dashboard shows one row per item during the migration.
    task_for_item: dict[str, dict] = {}
    task_owner: dict[str, str] = {}
    for item_id, row in tracking_by_id.items():
        task = open_task_by_id.get(item_id)
        if task is None:
            for task_id in _tracking_task_ids(row.get("task") or ""):
                candidate = open_task_by_id.get(task_id)
                if candidate is not None:
                    task = candidate
                    break
        if task is not None:
            task_for_item[item_id] = task
            task_owner[task["id"]] = item_id

    # `closes` children stay open in the tracking store; the dashboard hides
    # them under the parent row and uses the highest priority among parent and
    # children.
    covered_by: dict[str, str] = {}
    children_by_parent: dict[str, list[str]] = {}
    for task in open_tasks:
        task_id = task["id"]
        parent_id = task_owner.get(task_id, task_id)
        for raw_child in task.get("closes") or []:
            if not isinstance(raw_child, str):
                continue
            child_id = raw_child.strip()
            if not child_id or child_id == parent_id:
                continue
            if child_id not in tracking_by_id or child_id in covered_by:
                continue
            covered_by[child_id] = parent_id
            children_by_parent.setdefault(parent_id, []).append(child_id)

    def queue_detail(task: dict) -> dict:
        deps = [d for d in (task.get("depends_on") or []) if isinstance(d, str)]
        unmet = [d for d in deps if d not in done_ids]
        missing = [d for d in deps if d not in all_ids]
        progress = task.get("progress") or []
        stamps = [task.get("claimed_at")]
        if progress and isinstance(progress[0], dict):
            stamps.append(progress[0].get("at"))
        parsed_stamps = [p for p in (_parse_iso(s) for s in stamps) if p is not None]
        first_seen = min(parsed_stamps).isoformat().replace("+00:00", "Z") if parsed_stamps else None
        return {
            "goal": task.get("goal"),
            "spec": task.get("spec"),
            "branch": task.get("branch"),
            "lane": task.get("queue"),
            "phase": task.get("phase"),
            "stage": task.get("stage"),
            "depends_on": deps,
            "dep_status": {d: status_by_id.get(d, "missing") for d in deps},
            "blocked_by": unmet,
            "missing_deps": missing,
            "touches": task.get("touches") or [],
            "attempts": task.get("attempts"),
            "last_error": task.get("last_error"),
            "task_notes": task.get("notes"),
            "progress": progress[-5:],
            "pr": task.get("pr"),
            "claimed_at": task.get("claimed_at"),
            "first_seen": first_seen,
        }

    def covered_item_summaries(parent_id: str) -> list[dict]:
        summaries = []
        for child_id in children_by_parent.get(parent_id, []):
            row = tracking_by_id.get(child_id)
            if not row:
                continue
            path = _tracking_detail_path(row)
            summaries.append(
                {
                    "id": child_id,
                    "title": row.get("title") or child_id,
                    "kind": row.get("kind"),
                    "state": (row.get("state") or "").strip().lower(),
                    "priority": _priority_from_label(row.get("priority") or ""),
                    "priority_label": row.get("priority") or "",
                    "url": GITHUB_BLOB + path,
                    "detail": path,
                }
            )
        return summaries

    items: list[dict] = []

    # --- tracking items (non-terminal), merged with their queue task ------
    for row in tracking["items"]:
        state = (row.get("state") or "").strip().lower()
        if state in _TRACKING_TERMINAL_STATES:
            continue
        item_id = row["id"]
        task = task_for_item.get(item_id)
        child_ids = children_by_parent.get(item_id, [])
        child_rows = [tracking_by_id[cid] for cid in child_ids if cid in tracking_by_id]
        priority_label = _highest_priority_label(
            [row.get("priority") or ""] + [c.get("priority") or "" for c in child_rows]
        )
        date_text = row.get("date") or ""
        age_days = None
        if re.match(r"^\d{4}-\d{2}-\d{2}$", date_text):
            try:
                found = dt.date.fromisoformat(date_text)
                age_days = float((now.date() - found).days)
            except ValueError:
                age_days = None
        detail_path = _tracking_detail_path(row)
        task_ids = _tracking_task_ids(row.get("task") or "")
        tracking_detail = {
            "kind": row.get("kind"),
            "track": row.get("track"),
            "effort": row.get("effort"),
            "date": date_text,
            "updated": row.get("updated"),
            "task": row.get("task"),
            "task_ids": task_ids,
            "pr": row.get("pr"),
            "plan": row.get("plan"),
            "detail": detail_path,
        }
        if task is not None:
            deps = [d for d in (task.get("depends_on") or []) if isinstance(d, str)]
            unmet = [d for d in deps if d not in done_ids]
            missing = [d for d in deps if d not in all_ids]
            pr = task.get("pr")
            items.append(
                {
                    "key": f"tracking:{item_id}",
                    "source": "queue",
                    "id": item_id,
                    "title": row.get("title") or item_id,
                    "category": row.get("track") or "unknown",
                    "status": task.get("status") or "pending",
                    "status_label": _queue_status_label(task),
                    "status_group": _queue_group(task),
                    "state": state,
                    "terminal": False,
                    "queue_status": task.get("status") or "pending",
                    "ready": len(unmet) == 0,
                    "blocked_by": unmet,
                    "missing_deps": missing,
                    "age_days": age_days,
                    "lane": task.get("queue"),
                    "phase": task.get("phase"),
                    "task_priority": priority_label,
                    "tracking_priority": priority_label,
                    "url": _pr_url(pr) or GITHUB_BLOB + detail_path,
                    "covered_by": covered_by.get(item_id),
                    "detail": {
                        "tracking": tracking_detail,
                        "queue": queue_detail(task),
                        "covered_items": covered_item_summaries(item_id),
                        "covered_by": covered_by.get(item_id),
                    },
                }
            )
        else:
            items.append(
                {
                    "key": f"tracking:{item_id}",
                    "source": "tracking",
                    "id": item_id,
                    "title": row.get("title") or item_id,
                    "category": row.get("track") or "unknown",
                    "status": state,
                    "status_label": state,
                    "status_group": _tracking_status_group(state),
                    "state": state,
                    "terminal": False,
                    "queue_status": None,
                    "ready": None,
                    "blocked_by": [],
                    "missing_deps": [],
                    "age_days": age_days,
                    "lane": None,
                    "phase": None,
                    "task_priority": priority_label,
                    "tracking_priority": priority_label,
                    "url": GITHUB_BLOB + detail_path,
                    "covered_by": covered_by.get(item_id),
                    "detail": {
                        "tracking": tracking_detail,
                        "covered_items": covered_item_summaries(item_id),
                        "covered_by": covered_by.get(item_id),
                    },
                }
            )

    # --- terminal tracking items (resolved, wontfix) ----------------------
    for row in tracking["items"]:
        state = (row.get("state") or "").strip().lower()
        if state not in _TRACKING_TERMINAL_STATES:
            continue
        item_id = row["id"]
        priority_label = _highest_priority_label([row.get("priority") or ""])
        date_text = row.get("date") or ""
        age_days = None
        if re.match(r"^\d{4}-\d{2}-\d{2}$", date_text):
            try:
                found = dt.date.fromisoformat(date_text)
                age_days = float((now.date() - found).days)
            except ValueError:
                age_days = None
        detail_path = _tracking_detail_path(row)
        task_ids = _tracking_task_ids(row.get("task") or "")
        tracking_detail = {
            "kind": row.get("kind"),
            "track": row.get("track"),
            "effort": row.get("effort"),
            "date": date_text,
            "updated": row.get("updated"),
            "task": row.get("task"),
            "task_ids": task_ids,
            "pr": row.get("pr"),
            "plan": row.get("plan"),
            "detail": detail_path,
        }
        status_group, status_label = state, state.capitalize()
        items.append(
            {
                "key": f"tracking:{item_id}",
                "source": "tracking",
                "id": item_id,
                "title": row.get("title") or item_id,
                "category": row.get("track") or "unknown",
                "status": state,
                "status_label": status_label,
                "status_group": status_group,
                "state": state,
                "terminal": True,
                "queue_status": None,
                "ready": None,
                "blocked_by": [],
                "missing_deps": [],
                "age_days": age_days,
                "lane": None,
                "phase": None,
                "task_priority": priority_label,
                "tracking_priority": priority_label,
                "url": GITHUB_BLOB + detail_path,
                "covered_by": None,
                "detail": {
                    "tracking": tracking_detail,
                    "covered_items": [],
                    "covered_by": None,
                },
            }
        )

    # --- queue tasks without a tracking item (legacy synthetic ids) -------
    for task in open_tasks:
        task_id = task["id"]
        if task_id in task_owner:
            continue
        child_ids = children_by_parent.get(task_id, [])
        child_rows = [tracking_by_id[cid] for cid in child_ids if cid in tracking_by_id]
        priority_label = _highest_priority_label(
            [queue_task_priority(task_id)] + [c.get("priority") or "" for c in child_rows]
        )
        deps = [d for d in (task.get("depends_on") or []) if isinstance(d, str)]
        unmet = [d for d in deps if d not in done_ids]
        missing = [d for d in deps if d not in all_ids]
        phase = task.get("phase")
        category = f"Phase {phase}" if phase is not None else "Unphased"
        pr = task.get("pr")
        url = _pr_url(pr) or task.get("reference_url")
        qdetail = queue_detail(task)
        items.append(
            {
                "key": f"queue:{task_id}",
                "source": "queue",
                "id": task_id,
                "title": task.get("title") or task_id,
                "category": category,
                "status": task.get("status") or "pending",
                "status_label": _queue_status_label(task),
                "status_group": _queue_group(task),
                "state": task.get("status") or "pending",
                "terminal": False,
                "queue_status": task.get("status") or "pending",
                "ready": len(unmet) == 0,
                "blocked_by": unmet,
                "missing_deps": missing,
                "age_days": _age_days(qdetail["first_seen"], now),
                "lane": task.get("queue"),
                "phase": phase,
                "task_priority": priority_label,
                "tracking_priority": "",
                "url": url,
                "covered_by": None,
                "detail": {
                    "queue": qdetail,
                    "covered_items": covered_item_summaries(task_id),
                    "covered_by": None,
                },
            }
        )

    # --- apply auto priority + manual overlay -----------------------------
    for item in items:
        item["auto_category"] = item["category"]
        auto = auto_priority(item)
        item["auto_priority"] = auto
        override = meta_items.get(item["key"]) or {}
        manual_priority = override.get("priority")
        if manual_priority in PRIORITIES:
            item["priority"] = manual_priority
            item["priority_source"] = "manual"
        else:
            item["priority"] = auto
            item["priority_source"] = "auto"
        if override.get("category"):
            item["category"] = override["category"]
        item["notes"] = override.get("notes") or ""
        item["dismissed"] = bool(override.get("dismissed"))
        item["manual"] = {
            "priority": manual_priority if manual_priority in PRIORITIES else None,
            "category": override.get("category"),
            "notes": override.get("notes") or "",
            "dismissed": bool(override.get("dismissed")),
        }

    source_counts = {name: 0 for name in SOURCE_ORDER}
    covered_count = 0
    for item in items:
        if item.get("covered_by"):
            covered_count += 1
            continue
        source_counts[item["source"]] = source_counts.get(item["source"], 0) + 1

    sources = {
        "queue": {
            "ok": tasks_data["error"] is None,
            "count": source_counts["queue"],
            "error": tasks_data["error"],
            "updated_at": tasks_data["updated_at"],
        },
        "tracking": {
            "ok": tracking["error"] is None,
            "count": source_counts["tracking"],
            "covered": covered_count,
            "error": tracking["error"],
        },
    }

    revision_src = json.dumps(
        {"items": items, "sources": sources}, sort_keys=True, ensure_ascii=False
    )
    revision = hashlib.sha1(revision_src.encode("utf-8")).hexdigest()[:16]

    return {
        "generated_at": now.isoformat().replace("+00:00", "Z"),
        "revision": revision,
        "meta_updated_at": meta.get("updated_at"),
        "sources": sources,
        "items": items,
    }


# --------------------------------------------------------------------------
# Groom job (deterministic scan, then the on-demand backlog audit)
# --------------------------------------------------------------------------

_groom_lock = threading.Lock()
_groom_proc = None


def _read_json_file(path: Path):
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
        return data if isinstance(data, dict) else None
    except Exception:  # noqa: BLE001
        return None


def _write_json_atomic(path: Path, payload) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_suffix(path.suffix + ".tmp")
    tmp.write_text(json.dumps(payload, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    os.replace(tmp, path)


def _tail_text(path: Path, limit: int = 4000) -> str:
    try:
        text = path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return ""
    return text[-limit:]


def _pid_alive(pid: int) -> bool:
    if pid <= 0:
        return False
    if os.name == "nt":
        try:
            proc = subprocess.run(
                ["tasklist", "/FI", f"PID eq {pid}", "/NH", "/FO", "CSV"],
                capture_output=True,
                text=True,
                timeout=5,
            )
            return f'"{pid}"' in proc.stdout
        except Exception:  # noqa: BLE001
            return False
    try:
        os.kill(pid, 0)
        return True
    except OSError:
        return False


def start_groom() -> dict:
    """Run the deterministic scan, then start scripts/backlog-audit.ps1."""
    global _groom_proc
    scan = None
    scan_error = None
    try:
        scan = scan_backlog()
    except Exception as exc:  # noqa: BLE001
        scan_error = str(exc)
    with _groom_lock:
        if _groom_proc is not None and _groom_proc.poll() is None:
            return {
                "started": False,
                "running": True,
                "pid": _groom_proc.pid,
                "error": "a backlog audit is already running",
                "scan": scan,
            }
        if not GROOM_SCRIPT.exists():
            return {
                "started": False,
                "error": f"script not found: {GROOM_SCRIPT}",
                "scan": scan,
            }
        pwsh = shutil.which("pwsh") or shutil.which("powershell")
        if not pwsh:
            return {"started": False, "error": "pwsh was not found on PATH", "scan": scan}
        QUEUE_DIR.mkdir(parents=True, exist_ok=True)
        cmd = [
            pwsh,
            "-NoProfile",
            "-NonInteractive",
            "-File",
            str(GROOM_SCRIPT),
            "-Root",
            str(ROOT),
            "-QueuePath",
            str(TASKS_PATH),
            "-LogPath",
            str(GROOM_LOG_PATH),
        ]
        creationflags = 0
        if os.name == "nt":
            creationflags = getattr(subprocess, "CREATE_NO_WINDOW", 0) | getattr(
                subprocess, "CREATE_NEW_PROCESS_GROUP", 0
            )
        try:
            GROOM_LOG_PATH.write_text("", encoding="utf-8")
        except OSError:
            pass
        log = open(GROOM_OUT_PATH, "w", encoding="utf-8")
        try:
            proc = subprocess.Popen(
                cmd,
                cwd=str(ROOT),
                stdout=log,
                stderr=subprocess.STDOUT,
                stdin=subprocess.DEVNULL,
                creationflags=creationflags,
            )
        finally:
            log.close()
        _groom_proc = proc
        started_at = _now().isoformat().replace("+00:00", "Z")
        _write_json_atomic(
            GROOM_STATUS_PATH,
            {
                "state": "running",
                "pid": proc.pid,
                "started_at": started_at,
                "finished_at": None,
                "exit_code": None,
                "deliverable_path": str(ROOT / "docs" / "tracking" / "items.csv"),
                "log_path": str(GROOM_LOG_PATH),
            },
        )
        result = {
            "started": True,
            "running": True,
            "pid": proc.pid,
            "log_path": str(GROOM_LOG_PATH),
            "scan": scan,
        }
        if scan_error:
            result["scan_error"] = scan_error
        return result


def groom_job_status() -> dict:
    global _groom_proc
    status = _read_json_file(GROOM_STATUS_PATH) or {}
    with _groom_lock:
        proc = _groom_proc
        if proc is not None:
            code = proc.poll()
            if code is None:
                status.update({"state": "running", "running": True, "pid": proc.pid})
            else:
                _groom_proc = None
                if status.get("state") in (None, "running"):
                    status["state"] = "done" if code == 0 else "failed"
                status["exit_code"] = code
                status["running"] = False
                if not status.get("finished_at"):
                    status["finished_at"] = _now().isoformat().replace("+00:00", "Z")
                _write_json_atomic(GROOM_STATUS_PATH, status)
        else:
            state = status.get("state") or "idle"
            status["state"] = state
            if state == "running":
                pid = status.get("pid")
                if not (isinstance(pid, int) and _pid_alive(pid)):
                    status["state"] = "failed"
                    status["running"] = False
                    status["error"] = "backlog audit process is no longer running"
                    _write_json_atomic(GROOM_STATUS_PATH, status)
                else:
                    status["running"] = True
            else:
                status["running"] = False
    tail = _tail_text(GROOM_LOG_PATH)
    if not tail:
        tail = _tail_text(GROOM_OUT_PATH)
    status["log_tail"] = tail
    status["log_path"] = str(GROOM_LOG_PATH)
    return status


def groom_status() -> dict:
    """Return the last scan report and the backlog audit job status."""
    return {
        "scan": _read_json_file(SCAN_REPORT_PATH),
        "audit": groom_job_status(),
    }

# --------------------------------------------------------------------------
# HTTP server
# --------------------------------------------------------------------------


class Handler(BaseHTTPRequestHandler):
    server_version = "BacklogDashboard/1.0"

    def log_message(self, fmt, *args):  # noqa: A003 - stdlib signature
        if VERBOSE:
            super().log_message(fmt, *args)

    def _send(self, status: int, body: bytes, content_type: str) -> None:
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(body)

    def _send_json(self, status: int, payload) -> None:
        body = json.dumps(payload, ensure_ascii=False).encode("utf-8")
        self._send(status, body, "application/json; charset=utf-8")

    def _action_allowed(self, action: str) -> bool:
        """Require a custom header (forces a CORS preflight) and a loopback Origin."""
        if self.headers.get("X-Backlog-Action") != action:
            self._send_json(403, {"error": f"missing X-Backlog-Action: {action} header"})
            return False
        origin = self.headers.get("Origin")
        if origin and not _is_loopback_origin(origin):
            self._send_json(403, {"error": "cross-origin request refused"})
            return False
        return True

    def do_GET(self):  # noqa: N802 - stdlib signature
        path = urlparse(self.path).path
        if path in ("/", "/index.html"):
            try:
                body = INDEX_PATH.read_bytes()
            except OSError:
                self._send(500, b"index.html is missing", "text/plain; charset=utf-8")
                return
            self._send(200, body, "text/html; charset=utf-8")
        elif path == "/api/backlog":
            try:
                self._send_json(200, build_backlog())
            except Exception as exc:  # noqa: BLE001
                self._send_json(500, {"error": str(exc)})
        elif path == "/api/scan":
            report = _read_json_file(SCAN_REPORT_PATH)
            self._send_json(
                200,
                {"report": report, "path": str(SCAN_REPORT_PATH)},
            )
        elif path == "/api/groom/status":
            self._send_json(200, groom_status())
        elif path == "/api/health":
            self._send_json(200, {"ok": True})
        else:
            self._send(404, b"not found", "text/plain; charset=utf-8")

    def do_POST(self):  # noqa: N802 - stdlib signature
        path = urlparse(self.path).path
        if path == "/api/scan":
            if not self._action_allowed("scan"):
                return
            try:
                report = scan_backlog()
                self._send_json(200, {"report": report, "path": str(SCAN_REPORT_PATH)})
            except Exception as exc:  # noqa: BLE001
                self._send_json(500, {"error": str(exc)})
            return
        if path == "/api/groom":
            if not self._action_allowed("groom"):
                return
            result = start_groom()
            if not result.get("started") and not result.get("running"):
                self._send_json(409, result)
                return
            self._send_json(202 if result.get("started") else 200, result)
            return
        if path != "/api/meta":
            self._send(404, b"not found", "text/plain; charset=utf-8")
            return
        try:
            length = int(self.headers.get("Content-Length") or 0)
            if length <= 0 or length > 1_000_000:
                raise ValueError("invalid body length")
            patch = json.loads(self.rfile.read(length).decode("utf-8"))
            if not isinstance(patch, dict):
                raise ValueError("body must be a JSON object")
            update_meta(patch)
            self._send_json(200, build_backlog())
        except Exception as exc:  # noqa: BLE001
            self._send_json(400, {"error": str(exc)})


def run_self_tests() -> int:
    """Exercise reconciliation, scan, and status helpers against a temp root."""
    import tempfile

    failures: list[str] = []

    def check(name: str, condition: bool, detail: str = "") -> None:
        if not condition:
            failures.append(f"{name}: {detail}" if detail else name)

    with tempfile.TemporaryDirectory(prefix="backlog-dashboard-selftest-") as tmp:
        root = Path(tmp)
        queue_dir = root / ".local" / "queue"
        queue_dir.mkdir(parents=True)
        (root / "docs" / "deferred" / "archive").mkdir(parents=True)

        tasks = {
            "updated_at": "2026-12-21T00:00:00Z",
            "tasks": [
                {
                    "id": "open-task",
                    "title": "Open task",
                    "status": "pending",
                    "goal": "Fix DEF-2026-12-01-alpha-issue",
                    "closes": ["T-7"],
                    "pr": "https://github.com/flex-connect/flex-odbc/pull/1187",
                },
                {
                    "id": "done-task",
                    "title": "Done task",
                    "status": "done",
                    "goal": "Fix DEF-2026-12-01-beta-issue",
                },
                {
                    "id": "field-task",
                    "title": "Field task",
                    "status": "claimed",
                    "queue": 1,
                    "goal": "Unrelated goal",
                },
                {
                    "id": "candidate-task",
                    "title": "Candidate task",
                    "status": "pending",
                    "stage": "pr_open",
                    "attempts": 1,
                    "goal": "Unrelated goal",
                },
                {
                    "id": "refactor-t-4-example",
                    "title": "Refactor example",
                    "status": "pending",
                    "goal": "Unrelated goal",
                    "pr": "https://github.com/flex-connect/flex-odbc/pull/1188",
                },
                {
                    "id": "issue-task",
                    "title": "Issue task",
                    "status": "pending",
                    "goal": "Track #42",
                },
                {
                    "id": "T-4",
                    "title": "Group T-4",
                    "status": "pending",
                    "goal": "Group T-4",
                    "closes": ["T-5"],
                },
                {
                    "id": "legacy-group",
                    "title": "Legacy group",
                    "status": "pending",
                    "goal": "Group T-9",
                    "closes": ["T-9"],
                },
                {
                    "id": "dep-task",
                    "title": "Dependent task",
                    "status": "pending",
                    "stage": "new",
                    "attempts": 0,
                    "goal": "Unrelated goal",
                    "depends_on": ["open-task"],
                },
            ],
        }
        (queue_dir / "tasks.json").write_text(json.dumps(tasks), encoding="utf-8")
        (root / "docs" / "deferred" / "open.md").write_text(
            "\n".join(
                [
                    "# Deferred",
                    "",
                    "### DEF-2026-12-01-alpha-issue — Alpha — open",
                    "- Function: SQLAlpha",
                    "",
                    "### DEF-2026-12-01-beta-issue — Beta — open",
                    "- Function: SQLBeta",
                    "",
                    "### DEF-2026-12-01-gamma-issue — Gamma — open",
                    "- Function: SQLGamma",
                    "- Task: field-task",
                    "",
                    "### DEF-2026-12-01-delta-issue — Delta — open",
                    "- Function: SQLDelta",
                    "- Task: ghost-task",
                    "",
                    "### DEF-2026-12-01-epsilon-issue — Epsilon — open",
                    "- Function: SQLEpsilon",
                    "",
                    "### DEF-2026-12-01-zeta-issue — Zeta — open",
                    "- Function: SQLZeta",
                    "",
                    "### DEF-2026-12-01-candidate-task — Candidate — open",
                    "- Function: SQLCandidate",
                    "",
                ]
            ),
            encoding="utf-8",
        )
        (root / "docs" / "deferred" / "archive" / "2026-12.md").write_text(
            "### DEF-2026-12-01-zeta-issue — Zeta — resolved (2026-12-02)\n",
            encoding="utf-8",
        )
        (root / "docs" / "deferred.md").write_text(
            "# Deferred\n\n| Month | Archive |\n|---|---|\n"
            "| 2026-12 | `docs/deferred/archive/2026-12.md` |\n",
            encoding="utf-8",
        )
        (root / "docs" / "tracking").mkdir(parents=True)
        (root / "docs" / "tracking" / "items.csv").write_text(
            "\n".join(
                [
                    "id,kind,state,track,priority,effort,date,title,task,pr,plan,updated",
                    "T-1,issue,open,compliance,high,M,2026-12-01,Alpha issue,open-task,,PT-01,2026-12-01",
                    "T-2,def,deferred,tooling,low,S,2026-12-02,Beta def,candidate-task,,,",
                    "T-3,grooming,resolved,docs,low,S,2026-12-03,Gamma resolved,,,,",
                    "T-4,issue,accepted,security,medium,M,2026-12-04,Delta accepted,,,,",
                    "T-5,issue,blocked,wire,high,L,2026-12-05,Epsilon blocked,,,,",
                    "T-6,grooming,doing,docs,medium,S,2026-12-06,Zeta doing,,,,",
                    "T-7,issue,disputed,odbc,low,S,2026-12-07,Eta disputed,,,,",
                    "T-8,issue,wontfix,odbc,low,S,2026-12-08,Theta wontfix,,,,",
                    "T-9,issue,open,odbc,high,S,2026-12-09,Iota open,,,,",
                ]
            )
            + "\n",
            encoding="utf-8",
        )
        (root / "docs" / "roadmap.md").write_text(
            "## Ledger\n\n| Phase | Status | Branch | Deferred |\n"
            "| --- | --- | --- | --- |\n"
            "| 12 | in progress (`feat/x`) | `feat/x` | none |\n",
            encoding="utf-8",
        )

        _set_root(root)
        with _issues_lock:
            _issues_cache.update(at=time.time(), data=[], error=None)

        check("loopback origin", _is_loopback_origin("http://127.0.0.1:8765"))
        check("loopback localhost", _is_loopback_origin("http://localhost:8765"))
        check("reject remote origin", not _is_loopback_origin("https://evil.example"))
        check("reject empty origin", not _is_loopback_origin(""))
        check("pid alive", _pid_alive(os.getpid()))
        check("pid dead", not _pid_alive(0))

        check(
            "issue covered",
            _issue_covered_by_task({"number": 42}, tasks["tasks"]) == "issue-task",
        )
        check(
            "issue not covered by substring",
            _issue_covered_by_task({"number": 4}, tasks["tasks"]) is None,
        )

        report = scan_backlog()
        summary = report["summary"]
        check("open defs", summary["open_defs"] == 7, str(summary))
        check("covered defs", summary["covered_defs"] == 3, str(summary))
        check("stale defs", summary["stale_defs"] == 1, str(summary))
        check("candidate links", summary["candidate_links"] == 1, str(summary))
        check("unlinked defs", summary["unlinked_defs"] == 3, str(summary))
        kinds = sorted(f["kind"] for f in report["findings"])
        check(
            "finding kinds",
            kinds
            == [
                "candidate-link",
                "missing-archive",
                "missing-archive",
                "missing-archive",
                "missing-archive",
                "missing-archive",
                "missing-archive",
                "missing-task",
                "resolved-in-open",
                "stale-def",
            ],
            str(kinds),
        )
        check("scan report written", SCAN_REPORT_PATH.exists())
        stored = _read_json_file(SCAN_REPORT_PATH)
        check("scan report readable", isinstance(stored, dict) and stored["summary"] == summary)

        backlog = build_backlog()
        by_key = {item["key"]: item for item in backlog["items"]}
        check("tracking open merged with queue task", by_key["tracking:T-1"]["source"] == "queue")
        check("tracking priority high", by_key["tracking:T-1"]["priority"] == "P1")
        check(
            "tracking task link",
            by_key["tracking:T-1"]["detail"]["tracking"]["task_ids"] == ["open-task"],
        )
        check(
            "merged queue detail",
            by_key["tracking:T-1"]["detail"]["queue"]["goal"]
            == "Fix DEF-2026-12-01-alpha-issue",
        )
        check("tracking deferred merged", by_key["tracking:T-2"]["source"] == "queue")
        check(
            "in-band retry row shows Fixing retry",
            by_key["tracking:T-2"]["status_label"] == "Fixing · retry"
            and by_key["tracking:T-2"]["status_group"] == "fixing",
            f"{by_key['tracking:T-2']['status_label']}/{by_key['tracking:T-2']['status_group']}",
        )
        check("tracking priority low", by_key["tracking:T-2"]["priority"] == "P3")
        check("tracking accepted merged", by_key["tracking:T-4"]["source"] == "queue")
        check("parent priority highest child", by_key["tracking:T-4"]["priority"] == "P1")
        check(
            "covered child listed",
            [c["id"] for c in by_key["tracking:T-4"]["detail"]["covered_items"]] == ["T-5"],
        )
        check("covered child hidden marker", by_key["tracking:T-5"]["covered_by"] == "T-4")
        check("covered child keeps own priority", by_key["tracking:T-5"]["priority"] == "P1")
        check("covered child status", by_key["tracking:T-5"]["status_group"] == "open")
        check("parent priority parent wins", by_key["tracking:T-1"]["priority"] == "P1")
        check("covered child under merged parent", by_key["tracking:T-7"]["covered_by"] == "T-1")
        check("tracking doing", by_key["tracking:T-6"]["status_group"] == "open")
        check("tracking priority medium", by_key["tracking:T-6"]["priority"] == "P2")
        check("tracking disputed", by_key["tracking:T-7"]["status_group"] == "open")
        check("tracking resolved included", by_key["tracking:T-3"]["status_group"] == "resolved")
        check("tracking resolved label", by_key["tracking:T-3"]["status_label"] == "Resolved")
        check("tracking resolved terminal", by_key["tracking:T-3"]["terminal"] is True)
        check("tracking wontfix included", by_key["tracking:T-8"]["status_group"] == "wontfix")
        check("tracking wontfix label", by_key["tracking:T-8"]["status_label"] == "Wontfix")
        check("tracking open not terminal", by_key["tracking:T-6"]["terminal"] is False)
        check("tracking accepted groups open", _tracking_status_group("accepted") == "open")
        check(
            "claimed label keeps stage",
            _queue_status_label({"status": "claimed", "stage": "reviewed"})
            == "Fixing · reviewed",
        )
        check(
            "in-band retry label is Fixing retry",
            _queue_status_label({"status": "pending", "stage": "pr_open", "attempts": 2})
            == "Fixing · retry",
        )
        check(
            "in-band retry is a fixing group",
            _queue_in_band_retry({"status": "pending", "stage": "pr_open", "attempts": 2}),
        )
        check(
            "new task label is Pending",
            _queue_status_label({"status": "pending", "stage": "new", "attempts": 0})
            == "Pending",
        )
        check(
            "oob requeue label keeps stage",
            _queue_status_label({"status": "pending", "stage": "reviewed", "attempts": 0})
            == "Pending · reviewed",
        )
        check(
            "oob requeue is not an in-band retry",
            not _queue_in_band_retry({"status": "pending", "stage": "reviewed", "attempts": 0}),
        )
        check(
            "blocked label keeps stage",
            _queue_status_label({"status": "blocked", "stage": "pr_open"})
            == "Blocked · pr_open",
        )
        check(
            "pending task with unmet dependency stays pending",
            _queue_group(
                {"status": "pending", "stage": "new", "attempts": 0, "depends_on": ["open-task"]}
            )
            == "pending",
        )
        check(
            "explicit blocked task is blocked",
            _queue_group({"status": "blocked", "stage": "pr_open", "attempts": 1}) == "blocked",
        )
        check(
            "pending task with unmet dependency groups pending",
            by_key["queue:dep-task"]["status_group"] == "pending",
            by_key["queue:dep-task"]["status_group"],
        )
        check(
            "pending task with unmet dependency keeps blocked_by",
            by_key["queue:dep-task"]["blocked_by"] == ["open-task"]
            and by_key["queue:dep-task"]["ready"] is False,
            f"{by_key['queue:dep-task']['blocked_by']}/{by_key['queue:dep-task']['ready']}",
        )
        check(
            "claimed task is fixing",
            _queue_group({"status": "claimed", "stage": "pr_open", "attempts": 1}) == "fixing",
        )
        check(
            "tracking url",
            by_key["tracking:T-6"]["url"].endswith("docs/tracking/items/2026-12/T-6.md"),
        )
        check(
            "tracking pr url not doubled",
            by_key["tracking:T-1"]["url"]
            == "https://github.com/flex-connect/flex-odbc/pull/1187",
            by_key["tracking:T-1"]["url"],
        )
        check(
            "queue pr url not doubled",
            by_key["queue:refactor-t-4-example"]["url"]
            == "https://github.com/flex-connect/flex-odbc/pull/1188",
            by_key["queue:refactor-t-4-example"]["url"],
        )
        check("pr url from bare number", _pr_url("1187") == GITHUB_PR + "1187")
        check("pr url from hash number", _pr_url("#1187") == GITHUB_PR + "1187")
        check("pr url empty", _pr_url("") == "")
        check("queue priority from linked tracking item", by_key["queue:field-task"]["priority"] == "P2")
        check(
            "queue priority from tracking id match",
            by_key["queue:refactor-t-4-example"]["priority"] == "P2",
        )
        check("legacy parent priority highest child", by_key["queue:legacy-group"]["priority"] == "P1")
        check(
            "legacy parent covered items",
            [c["id"] for c in by_key["queue:legacy-group"]["detail"]["covered_items"]] == ["T-9"],
        )
        check("legacy covered child", by_key["tracking:T-9"]["covered_by"] == "legacy-group")
        check(
            "claimed queue task uses tracking priority",
            by_key["queue:field-task"]["priority"] == "P2",
            by_key["queue:field-task"]["priority"],
        )
        check("tracking source count", backlog["sources"]["tracking"]["count"] == 3)
        check("tracking covered count", backlog["sources"]["tracking"]["covered"] == 3)
        check("queue source count", backlog["sources"]["queue"]["count"] == 8)
        check("no deferred source", "deferred" not in backlog["sources"])
        check("no issue source", "issues" not in backlog["sources"])

        status = groom_job_status()
        check("groom idle", status.get("state") == "idle" and not status.get("running"))
        groom = groom_status()
        check(
            "groom status",
            groom["scan"] is not None
            and groom["scan"]["summary"] == summary
            and groom["audit"].get("state") == "idle",
        )

    if failures:
        for failure in failures:
            print(f"FAIL: {failure}", file=sys.stderr)
        return 1
    print("backlog-dashboard self-test: ok")
    return 0


def main() -> int:
    global VERBOSE
    parser = argparse.ArgumentParser(description="Local flex-odbc backlog dashboard")
    parser.add_argument("--host", default="127.0.0.1", help="bind address (default 127.0.0.1)")
    parser.add_argument("--port", type=int, default=8765, help="port (default 8765)")
    parser.add_argument("--root", help="checkout root to read (default: primary checkout)")
    parser.add_argument("--open", action="store_true", help="open the dashboard in the browser")
    parser.add_argument("--verbose", action="store_true", help="log every HTTP request")
    parser.add_argument("--self-test", action="store_true", help="run built-in tests and exit")
    args = parser.parse_args()
    VERBOSE = args.verbose
    if args.root:
        _set_root(Path(args.root).resolve())
    if args.self_test:
        return run_self_tests()

    try:
        server = ThreadingHTTPServer((args.host, args.port), Handler)
    except OSError as exc:
        print(f"Cannot bind {args.host}:{args.port}: {exc}", file=sys.stderr)
        print("Is another dashboard already running? Try --port 8766.", file=sys.stderr)
        return 1

    url = f"http://{args.host}:{args.port}/"
    print(f"Backlog dashboard: {url}")
    print(f"  root:     {ROOT}")
    print(f"  queue:    {TASKS_PATH}")
    print(f"  tracking: {TRACKING_CSV_PATH}")
    print(f"  meta:     {META_PATH}")
    print("Press Ctrl+C to stop.")
    if args.open:
        threading.Timer(0.4, lambda: webbrowser.open(url)).start()
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        print("\nStopped.")
    finally:
        server.server_close()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
