#!/usr/bin/env python3
"""Local backlog dashboard for flex-odbc.

Reads the local task queue (.local/queue/tasks.json), the deferred log
(docs/deferred/open.md), open GitHub issues (via `gh`), and unapplied
proposals (.local/queue/{new-tasks,proposed,intake,proposals}), and serves a
live single-page dashboard on localhost.

Stdlib only (Python 3.10+). Manual priority/category/notes overrides are
stored in .local/queue/backlog-meta.json; source files are never modified.

Usage:
    python tools/backlog-dashboard/server.py --open
"""

from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import os
import re
import subprocess
import sys
import threading
import time
import webbrowser
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import urlparse

GITHUB_BLOB = "https://github.com/flex-connect/flex-odbc/blob/main/"
GITHUB_PR = "https://github.com/flex-connect/flex-odbc/pull/"

PRIORITIES = ("P0", "P1", "P2", "P3")
SOURCE_ORDER = ("queue", "deferred", "issue", "proposal")

VERBOSE = False

_cache_lock = threading.Lock()
_cache: dict[str, tuple[object, object]] = {}


def _find_primary_root() -> Path:
    """Return the checkout that owns .local/queue (the primary checkout).

    The tool may live in a linked worktree, where .local/ is absent; the
    queue and the deferred log live in the primary checkout.
    """
    here = Path(__file__).resolve().parents[2]
    if (here / ".local" / "queue").exists():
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
                candidate / "docs" / "deferred" / "open.md"
            ).exists():
                return candidate
    except Exception:  # noqa: BLE001 - fall back to the script's checkout
        pass
    return here


ROOT = _find_primary_root()
QUEUE_DIR = ROOT / ".local" / "queue"
TASKS_PATH = QUEUE_DIR / "tasks.json"
DEFERRED_PATH = ROOT / "docs" / "deferred" / "open.md"
META_PATH = QUEUE_DIR / "backlog-meta.json"
INDEX_PATH = Path(__file__).resolve().parent / "index.html"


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
    try:
        data = json.loads(TASKS_PATH.read_text(encoding="utf-8"))
        result = {
            "tasks": data.get("tasks", []) if isinstance(data, dict) else [],
            "updated_at": data.get("updated_at") if isinstance(data, dict) else None,
            "error": None,
        }
    except Exception as exc:  # noqa: BLE001 - surface any parse error in the UI
        result = {"tasks": [], "updated_at": None, "error": str(exc)}
    _cache_put("tasks", stamp, result)
    return result


def _github_heading_slug(heading: str) -> str:
    """Return the anchor GitHub generates for a Markdown heading."""
    text = re.sub(r"<[^>]+>", "", heading.strip().lower())
    text = re.sub(r"[^\w\- ]", "", text, flags=re.UNICODE)
    return text.replace(" ", "-")


def _resolve_detail_anchors(items: list[dict]) -> None:
    """Point each Detail anchor at the archive heading's GitHub slug.

    The deferred log stores the truncated item ID as the anchor, but GitHub
    derives the anchor from the full heading text (title and state included).
    """
    headings_by_path: dict[str, dict[str, str]] = {}
    for item in items:
        detail = (item["fields"].get("detail") or "").strip().strip("`").strip()
        if not detail:
            continue
        path_part, _, anchor = detail.partition("#")
        if not anchor or "://" in path_part:
            continue
        headings = headings_by_path.get(path_part)
        if headings is None:
            headings = {}
            try:
                target = ROOT / path_part
                for line in target.read_text(encoding="utf-8").splitlines():
                    if line.startswith("### "):
                        heading = line[4:].strip()
                        item_id = heading.split(" — ")[0].strip()
                        headings[item_id] = _github_heading_slug(heading)
            except OSError:
                pass
            headings_by_path[path_part] = headings
        resolved = headings.get(item["id"])
        if resolved:
            item["fields"]["detail"] = f"{path_part}#{resolved}"


def load_deferred():
    stamp = _stamp(DEFERRED_PATH)
    if stamp is None:
        return {"items": [], "error": "docs/deferred/open.md not found"}
    cached = _cache_get("deferred", stamp)
    if cached is not None:
        return cached
    try:
        text = DEFERRED_PATH.read_text(encoding="utf-8")
    except Exception as exc:  # noqa: BLE001
        return {"items": [], "error": str(exc)}
    items = []
    for block in re.split(r"(?m)^### ", text)[1:]:
        lines = block.splitlines()
        if not lines:
            continue
        head = lines[0].strip()
        parts = head.split(" — ")
        if len(parts) >= 3:
            item_id = parts[0].strip()
            state = parts[-1].strip()
            title = " — ".join(parts[1:-1]).strip()
        else:
            item_id = parts[0].strip()
            state = "open"
            title = " — ".join(parts[1:]).strip()
        fields = {}
        for line in lines[1:]:
            match = re.match(r"^- ([A-Za-z ]+):\s*(.*)$", line)
            if match:
                fields[match.group(1).strip().lower()] = match.group(2).strip()
        items.append({"id": item_id, "title": title, "state": state, "fields": fields})
    _resolve_detail_anchors(items)
    result = {"items": items, "error": None}
    _cache_put("deferred", stamp, result)
    return result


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


def _rel(path: Path) -> str:
    try:
        return path.relative_to(ROOT).as_posix()
    except ValueError:
        return path.as_posix()


def load_proposals(queue_ids: set[str]):
    """Unapplied proposal/new-task records, deduped by id against the queue."""
    items = []
    seen: set[str] = set()

    def add_record(rec, path: Path, kind: str, category: str, status_label: str):
        tid = rec.get("id")
        if not tid or tid in queue_ids or tid in seen:
            return
        seen.add(tid)
        items.append(
            {
                "id": tid,
                "task": rec,
                "kind": kind,
                "category": category,
                "status_label": status_label,
                "source_file": _rel(path),
                "proposal_file": None,
                "created_at": None,
                "stale_hint": None,
            }
        )

    # new-tasks: keep the newest file per id.
    new_tasks: dict[str, tuple[float, Path, dict]] = {}
    for path in sorted((QUEUE_DIR / "new-tasks").glob("*.json")):
        try:
            rec = json.loads(path.read_text(encoding="utf-8"))
        except Exception:  # noqa: BLE001
            continue
        if not isinstance(rec, dict) or not rec.get("id"):
            continue
        mtime = path.stat().st_mtime
        prev = new_tasks.get(rec["id"])
        if prev is None or mtime > prev[0]:
            new_tasks[rec["id"]] = (mtime, path, rec)
    for _mtime, path, rec in sorted(new_tasks.values(), key=lambda x: x[1].name):
        add_record(rec, path, "new-task", "New task", "New task (not queued)")

    for dirname, category, label in (
        ("proposed", "Proposed", "Proposed (not queued)"),
        ("intake", "Intake", "Intake (not queued)"),
    ):
        for path in sorted((QUEUE_DIR / dirname).glob("*.json")):
            try:
                rec = json.loads(path.read_text(encoding="utf-8"))
            except Exception:  # noqa: BLE001
                continue
            if isinstance(rec, dict):
                add_record(rec, path, dirname, category, label)

    # proposals: add operations whose task id is not in the queue; keep the
    # latest proposal per id.
    adds: dict[str, tuple[str, dict, Path]] = {}
    for path in sorted((QUEUE_DIR / "proposals").glob("*.json")):
        try:
            prop = json.loads(path.read_text(encoding="utf-8"))
        except Exception:  # noqa: BLE001
            continue
        if not isinstance(prop, dict):
            continue
        created = prop.get("created_at") or ""
        for op in prop.get("operations") or []:
            if not isinstance(op, dict) or op.get("op") != "add":
                continue
            task = op.get("task") or {}
            tid = task.get("id") if isinstance(task, dict) else None
            if not tid or tid in queue_ids or tid in seen:
                continue
            prev = adds.get(tid)
            if prev is None or created >= prev[0]:
                adds[tid] = (created, task, path)
    now = _now()
    for tid, (created, task, path) in sorted(adds.items()):
        if tid in seen:
            continue
        seen.add(tid)
        age = _age_days(created, now)
        stale = None
        if age is not None and age > 7:
            stale = f"proposal from {created[:10]} — may be superseded"
        items.append(
            {
                "id": tid,
                "task": task,
                "kind": "proposal",
                "category": "Proposal",
                "status_label": "Proposed (unapplied)",
                "source_file": _rel(path),
                "proposal_file": _rel(path),
                "created_at": created or None,
                "stale_hint": stale,
            }
        )
    return items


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
        if item["status"] == "claimed":
            return "P0"
        if item.get("ready"):
            return "P1" if item.get("lane") == 1 else "P2"
        return "P3"
    if source == "deferred":
        state = (item.get("state") or "").lower()
        if "operator" in state or "documentation lock" in state:
            return "P1"
        if "by design" in state:
            return "P3"
        if "open" in state:
            return "P2"
        return "P3"
    if source == "issue":
        for label in item.get("detail", {}).get("labels") or []:
            match = re.search(r"\bP([0-3])\b", label, re.IGNORECASE)
            if match:
                return "P" + match.group(1)
        return "P2"
    if source == "proposal":
        return "P3" if item.get("detail", {}).get("kind") == "proposal" else "P2"
    return "P2"


def _queue_status_label(task: dict) -> str:
    status = task.get("status") or "pending"
    stage = task.get("stage")
    if status == "claimed":
        return f"Fixing · {stage}" if stage else "Fixing"
    if status == "pending":
        return f"Pending · {stage}" if stage else "Pending"
    if status == "blocked":
        return f"Blocked · {stage}" if stage else "Blocked"
    return status


def build_backlog() -> dict:
    now = _now()
    tasks_data = load_tasks()
    tasks = tasks_data["tasks"]
    all_ids = {t.get("id") for t in tasks if isinstance(t, dict) and t.get("id")}
    status_by_id = {
        t.get("id"): t.get("status") for t in tasks if isinstance(t, dict) and t.get("id")
    }
    done_ids = {tid for tid, status in status_by_id.items() if status == "done"}
    meta = load_meta()
    meta_items = meta.get("items") or {}

    items: list[dict] = []

    # --- queue tasks (open only) -----------------------------------------
    for task in tasks:
        if not isinstance(task, dict) or not task.get("id"):
            continue
        if task.get("status") == "done":
            continue
        deps = [d for d in (task.get("depends_on") or []) if isinstance(d, str)]
        unmet = [d for d in deps if d not in done_ids]
        missing = [d for d in deps if d not in all_ids]
        ready = len(unmet) == 0
        phase = task.get("phase")
        category = f"Phase {phase}" if phase is not None else "Unphased"
        pr = task.get("pr")
        url = f"{GITHUB_PR}{pr}" if pr else task.get("reference_url")
        status = task.get("status") or "pending"
        if status == "claimed":
            group = "fixing"
        elif status == "blocked":
            group = "blocked"
        elif status == "pending":
            group = "pending"
        else:
            group = "pending" if ready else "blocked"
        # Age: earliest known timestamp for the task (claim time or first
        # progress event); pending tasks without either have no age.
        stamps = [task.get("claimed_at")]
        progress = task.get("progress") or []
        if progress and isinstance(progress[0], dict):
            stamps.append(progress[0].get("at"))
        parsed_stamps = [p for p in (_parse_iso(s) for s in stamps) if p is not None]
        first_seen = min(parsed_stamps).isoformat().replace("+00:00", "Z") if parsed_stamps else None
        items.append(
            {
                "key": f"queue:{task['id']}",
                "source": "queue",
                "id": task["id"],
                "title": task.get("title") or task["id"],
                "category": category,
                "status": status,
                "status_label": _queue_status_label(task),
                "status_group": group,
                "state": status,
                "ready": ready,
                "blocked_by": unmet,
                "missing_deps": missing,
                "age_days": _age_days(first_seen, now),
                "lane": task.get("queue"),
                "phase": phase,
                "url": url,
                "detail": {
                    "goal": task.get("goal"),
                    "spec": task.get("spec"),
                    "branch": task.get("branch"),
                    "lane": task.get("queue"),
                    "phase": phase,
                    "stage": task.get("stage"),
                    "depends_on": deps,
                    "dep_status": {d: status_by_id.get(d, "missing") for d in deps},
                    "blocked_by": unmet,
                    "touches": task.get("touches") or [],
                    "attempts": task.get("attempts"),
                    "last_error": task.get("last_error"),
                    "task_notes": task.get("notes"),
                    "progress": (task.get("progress") or [])[-5:],
                    "pr": pr,
                    "claimed_at": task.get("claimed_at"),
                    "first_seen": first_seen,
                },
            }
        )

    # --- deferred items ---------------------------------------------------
    deferred = load_deferred()
    for entry in deferred["items"]:
        fields = entry["fields"]
        state = entry["state"]
        date_match = re.match(r"DEF-(\d{4})-(\d{2})-(\d{2})", entry["id"])
        age_days = None
        if date_match:
            try:
                found = dt.date(
                    int(date_match.group(1)),
                    int(date_match.group(2)),
                    int(date_match.group(3)),
                )
                age_days = float((now.date() - found).days)
            except ValueError:
                age_days = None
        detail_path = (fields.get("detail") or "").strip().strip("`").strip()
        url = GITHUB_BLOB + detail_path if detail_path else GITHUB_BLOB + "docs/deferred/open.md"
        lowered = state.lower()
        if "accepted" in lowered:
            group = "accepted"
        elif "open" in lowered:
            group = "open"
        else:
            group = "deferred"
        items.append(
            {
                "key": f"deferred:{entry['id']}",
                "source": "deferred",
                "id": entry["id"],
                "title": entry["title"],
                "category": fields.get("function") or "unknown",
                "status": state,
                "status_label": state,
                "status_group": group,
                "state": state,
                "ready": None,
                "blocked_by": [],
                "missing_deps": [],
                "age_days": age_days,
                "lane": None,
                "phase": None,
                "url": url,
                "detail": {
                    "function": fields.get("function"),
                    "needed": fields.get("needed"),
                    "draft": fields.get("draft"),
                    "detail": detail_path,
                    "found_by": fields.get("found by"),
                    "observed": fields.get("observed"),
                    "expected": fields.get("expected"),
                },
            }
        )

    # --- GitHub issues ----------------------------------------------------
    issues, issue_error = load_issues()
    for issue in issues:
        if not isinstance(issue, dict) or issue.get("number") is None:
            continue
        labels = [
            lab.get("name")
            for lab in (issue.get("labels") or [])
            if isinstance(lab, dict) and lab.get("name")
        ]
        milestone = issue.get("milestone")
        items.append(
            {
                "key": f"issue:{issue['number']}",
                "source": "issue",
                "id": f"#{issue['number']}",
                "title": issue.get("title") or f"Issue #{issue['number']}",
                "category": labels[0] if labels else "issue",
                "status": "open",
                "status_label": "Open issue",
                "status_group": "open",
                "state": "open",
                "ready": None,
                "blocked_by": [],
                "missing_deps": [],
                "age_days": _age_days(issue.get("createdAt"), now),
                "lane": None,
                "phase": None,
                "url": issue.get("url"),
                "detail": {
                    "body": (issue.get("body") or "")[:4000],
                    "labels": labels,
                    "assignees": [
                        a.get("login")
                        for a in (issue.get("assignees") or [])
                        if isinstance(a, dict) and a.get("login")
                    ],
                    "milestone": milestone.get("title") if isinstance(milestone, dict) else None,
                    "created_at": issue.get("createdAt"),
                    "updated_at": issue.get("updatedAt"),
                },
            }
        )

    # --- unapplied proposals / new tasks ----------------------------------
    for prop in load_proposals(all_ids):
        task = prop["task"]
        phase = task.get("phase")
        items.append(
            {
                "key": f"proposal:{prop['id']}",
                "source": "proposal",
                "id": prop["id"],
                "title": task.get("title") or prop["id"],
                "category": prop["category"],
                "status": "proposed",
                "status_label": prop["status_label"],
                "status_group": "proposed",
                "state": "proposed",
                "ready": None,
                "blocked_by": [],
                "missing_deps": [],
                "age_days": _age_days(prop.get("created_at"), now),
                "lane": task.get("queue"),
                "phase": phase,
                "url": None,
                "detail": {
                    "kind": prop["kind"],
                    "goal": task.get("goal"),
                    "phase": phase,
                    "spec": task.get("spec"),
                    "branch": task.get("branch"),
                    "lane": task.get("queue"),
                    "touches": task.get("touches") or [],
                    "depends_on": task.get("depends_on") or [],
                    "source_file": prop["source_file"],
                    "proposal_file": prop.get("proposal_file"),
                    "proposal_created_at": prop.get("created_at"),
                    "stale_hint": prop.get("stale_hint"),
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
    for item in items:
        source_counts[item["source"]] = source_counts.get(item["source"], 0) + 1

    sources = {
        "queue": {
            "ok": tasks_data["error"] is None,
            "count": source_counts["queue"],
            "error": tasks_data["error"],
            "updated_at": tasks_data["updated_at"],
        },
        "deferred": {
            "ok": deferred["error"] is None,
            "count": source_counts["deferred"],
            "error": deferred["error"],
        },
        "issues": {
            "ok": issue_error is None,
            "count": source_counts["issue"],
            "error": issue_error,
        },
        "proposals": {
            "ok": True,
            "count": source_counts["proposal"],
            "error": None,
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
        elif path == "/api/health":
            self._send_json(200, {"ok": True})
        else:
            self._send(404, b"not found", "text/plain; charset=utf-8")

    def do_POST(self):  # noqa: N802 - stdlib signature
        path = urlparse(self.path).path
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


def main() -> int:
    global VERBOSE
    parser = argparse.ArgumentParser(description="Local flex-odbc backlog dashboard")
    parser.add_argument("--host", default="127.0.0.1", help="bind address (default 127.0.0.1)")
    parser.add_argument("--port", type=int, default=8765, help="port (default 8765)")
    parser.add_argument("--open", action="store_true", help="open the dashboard in the browser")
    parser.add_argument("--verbose", action="store_true", help="log every HTTP request")
    args = parser.parse_args()
    VERBOSE = args.verbose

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
    print(f"  deferred: {DEFERRED_PATH}")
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
