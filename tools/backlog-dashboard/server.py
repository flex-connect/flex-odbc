#!/usr/bin/env python3
"""Local backlog dashboard for flex-odbc.

Reads the local task queue (.local/queue/tasks.json), the deferred log
(docs/deferred/open.md), and open GitHub issues (via `gh`); serves a live
single-page dashboard on localhost.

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
import shutil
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
SOURCE_ORDER = ("queue", "deferred", "issue")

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


TOOL_ROOT = Path(__file__).resolve().parents[2]
ROOT = _find_primary_root()
QUEUE_DIR = ROOT / ".local" / "queue"
TASKS_PATH = QUEUE_DIR / "tasks.json"
DEFERRED_PATH = ROOT / "docs" / "deferred" / "open.md"
DEFERRED_INDEX_PATH = ROOT / "docs" / "deferred.md"
ARCHIVE_DIR = ROOT / "docs" / "deferred" / "archive"
ROADMAP_PATH = ROOT / "docs" / "roadmap.md"
META_PATH = QUEUE_DIR / "backlog-meta.json"
SCAN_REPORT_PATH = QUEUE_DIR / "backlog-scan.json"
CONSOLIDATE_STATUS_PATH = QUEUE_DIR / "backlog-consolidate-status.json"
CONSOLIDATE_LOG_PATH = QUEUE_DIR / "backlog-consolidate.log"
CONSOLIDATE_OUT_PATH = QUEUE_DIR / "backlog-consolidate.out"
CONSOLIDATE_SCRIPT = TOOL_ROOT / "scripts" / "backlog-consolidate.ps1"
INDEX_PATH = Path(__file__).resolve().parent / "index.html"


def _set_root(root: Path) -> None:
    """Point every data path at another checkout (used by --root and tests)."""
    global ROOT, QUEUE_DIR, TASKS_PATH, DEFERRED_PATH, DEFERRED_INDEX_PATH
    global ARCHIVE_DIR, ROADMAP_PATH, META_PATH, SCAN_REPORT_PATH
    global CONSOLIDATE_STATUS_PATH, CONSOLIDATE_LOG_PATH, CONSOLIDATE_OUT_PATH
    ROOT = root
    QUEUE_DIR = ROOT / ".local" / "queue"
    TASKS_PATH = QUEUE_DIR / "tasks.json"
    DEFERRED_PATH = ROOT / "docs" / "deferred" / "open.md"
    DEFERRED_INDEX_PATH = ROOT / "docs" / "deferred.md"
    ARCHIVE_DIR = ROOT / "docs" / "deferred" / "archive"
    ROADMAP_PATH = ROOT / "docs" / "roadmap.md"
    META_PATH = QUEUE_DIR / "backlog-meta.json"
    SCAN_REPORT_PATH = QUEUE_DIR / "backlog-scan.json"
    CONSOLIDATE_STATUS_PATH = QUEUE_DIR / "backlog-consolidate-status.json"
    CONSOLIDATE_LOG_PATH = QUEUE_DIR / "backlog-consolidate.log"
    CONSOLIDATE_OUT_PATH = QUEUE_DIR / "backlog-consolidate.out"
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


def _deferred_status_group(state: str) -> str:
    """Map a deferred item's raw state label to a canonical filter group."""
    lowered = (state or "").strip().lower()
    if lowered.startswith("accepted"):
        return "accepted"
    if lowered.startswith("deferred") or "deferred" in lowered:
        return "deferred"
    if lowered.startswith("open") or lowered.endswith(" open"):
        return "open"
    if lowered.startswith("documented"):
        return "documented"
    if lowered.startswith("capture"):
        return "capture"
    return "other"


# --------------------------------------------------------------------------
# Reconciliation: deferred log <-> queue tasks
# --------------------------------------------------------------------------

_DEF_ID_RE = re.compile(r"DEF-\d{4}-\d{2}-\d{2}-[a-z0-9]+(?:-[a-z0-9]+)*")

# Generic words that do not identify a task on their own. A candidate match
# requires every remaining token of the task id to appear in the DEF id.
_CANDIDATE_STOP_TOKENS = {
    "the", "and", "for", "with", "from", "into", "that", "this", "only",
    "task", "tasks", "fix", "add", "test", "tests", "spec", "specs", "docs",
    "tooling", "phase", "part", "decision", "implementation", "config",
    "sample", "samples", "host", "wire", "rule", "rules", "deferred", "entry",
    "entries", "close", "lane", "lanes", "update", "remove", "support", "adr",
    "sql", "open", "resolved", "capture", "deviation", "documented",
    "accepted", "blocked", "reference", "conflict", "limitation", "gap",
    "issue", "issues", "item", "items", "bug", "bugs", "pr", "prs", "ci",
    "job", "jobs", "check", "checks", "script", "scripts", "gate", "queue",
    "runner", "workflow", "workflows", "build", "release", "version",
    "cleanup", "clean", "fixes", "bugfix", "follow", "followup", "slice",
}


def _task_text(task: dict) -> str:
    parts = [task.get("goal"), task.get("notes"), task.get("title")]
    return " ".join(p for p in parts if isinstance(p, str))


def _task_id_tokens(task_id: str) -> list[str]:
    tokens = []
    for token in re.split(r"[^a-z0-9]+", (task_id or "").lower()):
        if len(token) >= 3 and token not in _CANDIDATE_STOP_TOKENS:
            tokens.append(token)
    return tokens


def _token_in_def(token: str, def_id: str) -> bool:
    if token in def_id:
        return True
    for segment in def_id.split("-"):
        if len(segment) >= 4 and (token.startswith(segment) or segment.startswith(token)):
            return True
    return False


def _candidate_match(task_id: str, def_id: str) -> bool:
    tokens = _task_id_tokens(task_id)
    if not tokens:
        return False
    return all(_token_in_def(token, def_id) for token in tokens)


def _def_task_ids(fields: dict) -> list[str]:
    raw = fields.get("task") or ""
    ids = []
    for token in re.split(r"[,\s]+", raw):
        token = token.strip().strip("`.,;").strip()
        if token:
            ids.append(token)
    return ids


def reconcile_deferred(deferred_items: list[dict], tasks: list[dict]) -> None:
    """Annotate each deferred item with its queue-task links and link state.

    Explicit links come from a `- Task: <id>` field on the DEF entry and from
    DEF ids named in a task's goal/notes/title. A conservative candidate match
    (every significant token of the task id appears in the DEF id) covers
    tasks that implement a DEF without naming its id.
    """
    task_by_id = {
        t.get("id"): t for t in tasks if isinstance(t, dict) and t.get("id")
    }
    open_tasks = [
        t for t in tasks
        if isinstance(t, dict) and t.get("id") and t.get("status") != "done"
    ]
    open_ids = {d["id"] for d in deferred_items}
    links_by_def: dict[str, list[dict]] = {d["id"]: [] for d in deferred_items}

    for task in tasks:
        if not isinstance(task, dict) or not task.get("id"):
            continue
        text = _task_text(task)
        for def_id in open_ids:
            if def_id in text:
                links_by_def[def_id].append(
                    {
                        "id": task["id"],
                        "status": task.get("status") or "pending",
                        "source": "task-text",
                    }
                )

    for item in deferred_items:
        for task_id in _def_task_ids(item["fields"]):
            task = task_by_id.get(task_id)
            links_by_def[item["id"]].append(
                {
                    "id": task_id,
                    "status": (task.get("status") or "pending") if task else "missing",
                    "source": "def-task-field",
                }
            )

    for item in deferred_items:
        links = links_by_def[item["id"]]
        if any(l["status"] not in ("done", "missing") for l in links):
            continue
        for task in open_tasks:
            if _candidate_match(task["id"], item["id"]):
                links.append(
                    {
                        "id": task["id"],
                        "status": task.get("status") or "pending",
                        "source": "candidate",
                    }
                )

    for item in deferred_items:
        links = links_by_def[item["id"]]
        seen = set()
        unique = []
        for link in links:
            key = (link["id"], link["source"])
            if key in seen:
                continue
            seen.add(key)
            unique.append(link)
        open_links = [l for l in unique if l["status"] not in ("done", "missing")]
        done_links = [l for l in unique if l["status"] == "done"]
        if open_links:
            state = "covered"
        elif done_links:
            state = "stale"
        else:
            state = "open"
        item["link_state"] = state
        item["linked_tasks"] = unique
        item["reconciled"] = state in ("covered", "stale")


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


def _load_archive_status() -> dict[str, str]:
    """Return DEF id -> archive heading state for every archive month file."""
    status: dict[str, str] = {}
    if not ARCHIVE_DIR.is_dir():
        return status
    for path in sorted(ARCHIVE_DIR.glob("*.md")):
        try:
            text = path.read_text(encoding="utf-8")
        except OSError:
            continue
        for block in re.split(r"(?m)^### ", text)[1:]:
            lines = block.splitlines()
            head = lines[0].strip() if lines else ""
            parts = head.split(" — ")
            if len(parts) >= 3:
                status[parts[0].strip()] = parts[-1].strip()
    return status


def _deferred_index_count():
    try:
        text = DEFERRED_INDEX_PATH.read_text(encoding="utf-8")
    except OSError:
        return None
    match = re.search(r"Open items:\s*(\d+)\s+in\s+`docs/deferred/open\.md`", text)
    return int(match.group(1)) if match else None


def _roadmap_ledger_rows() -> list[dict]:
    try:
        lines = ROADMAP_PATH.read_text(encoding="utf-8").splitlines()
    except OSError:
        return []
    rows = []
    in_ledger = False
    for line in lines:
        if line.startswith("## Ledger"):
            in_ledger = True
            continue
        if in_ledger and line.startswith("## "):
            break
        if not in_ledger or not line.strip().startswith("|"):
            continue
        cells = [c.strip() for c in line.strip().strip("|").split("|")]
        if len(cells) < 4 or not re.match(r"^\d+[a-z]?$", cells[0]):
            continue
        rows.append(
            {
                "phase": cells[0],
                "status": cells[1],
                "branch": cells[2],
                "deferred": cells[3],
            }
        )
    return rows


def _branch_merged(branch: str) -> bool:
    if not branch:
        return False
    try:
        proc = subprocess.run(
            ["git", "-C", str(ROOT), "merge-base", "--is-ancestor", branch, "main"],
            capture_output=True,
            text=True,
            timeout=10,
        )
        return proc.returncode == 0
    except Exception:  # noqa: BLE001
        return False


def _issue_covered_by_task(issue: dict, tasks: list[dict]) -> str | None:
    number = issue.get("number")
    if number is None:
        return None
    pattern = re.compile(rf"(?<!\d)#{number}(?!\d)")
    for task in tasks:
        if not isinstance(task, dict) or not task.get("id"):
            continue
        blob = " ".join(
            str(task.get(k) or "") for k in ("goal", "notes", "title", "reference_url")
        )
        if pattern.search(blob) or f"/issues/{number}" in blob:
            return task["id"]
    return None


def scan_backlog() -> dict:
    """Run the deterministic reconciliation scan and write the local report."""
    now = _now()
    tasks_data = load_tasks()
    tasks = tasks_data["tasks"]
    deferred = load_deferred()
    items = deferred["items"]
    reconcile_deferred(items, tasks)
    archive = _load_archive_status()
    findings: list[dict] = []

    def add(kind, severity, item_id, title, detail, **extra):
        finding = {
            "kind": kind,
            "severity": severity,
            "id": item_id,
            "title": title,
            "detail": detail,
        }
        finding.update(extra)
        findings.append(finding)

    covered = []
    stale = []
    candidates = []
    for item in items:
        links = item.get("linked_tasks") or []
        open_links = [l for l in links if l["status"] not in ("done", "missing")]
        done_links = [l for l in links if l["status"] == "done"]
        missing_links = [l for l in links if l["status"] == "missing"]
        explicit = [l for l in links if l["source"] != "candidate"]
        if item["link_state"] == "covered":
            covered.append(
                {"def_id": item["id"], "title": item["title"], "tasks": open_links}
            )
            if not explicit:
                candidates.append(
                    {"def_id": item["id"], "title": item["title"], "tasks": open_links}
                )
                add(
                    "candidate-link",
                    "info",
                    item["id"],
                    item["title"],
                    "No explicit link; matched open task(s) by id: "
                    + ", ".join(l["id"] for l in open_links)
                    + ". Add `- Task: <id>` to the DEF entry or name the DEF id in the task goal.",
                    task_ids=[l["id"] for l in open_links],
                )
        elif item["link_state"] == "stale":
            stale.append(
                {"def_id": item["id"], "title": item["title"], "tasks": done_links}
            )
            add(
                "stale-def",
                "warning",
                item["id"],
                item["title"],
                "Linked task(s) are done but the DEF is still open: "
                + ", ".join(l["id"] for l in done_links)
                + ". Close it in the archive and remove it from open.md, or record why it is a follow-up.",
                task_ids=[l["id"] for l in done_links],
            )
        for link in missing_links:
            add(
                "missing-task",
                "error",
                item["id"],
                item["title"],
                f"`- Task: {link['id']}` names a task that is not in the queue.",
                task_ids=[link["id"]],
            )
        archive_state = archive.get(item["id"])
        if archive_state and archive_state.lower().startswith("resolved"):
            add(
                "resolved-in-open",
                "error",
                item["id"],
                item["title"],
                f"The archive entry is '{archive_state}' but the item is still in open.md.",
            )

    # Open tasks that reference a DEF id that is no longer open.
    open_def_ids = {item["id"] for item in items}
    for task in tasks:
        if not isinstance(task, dict) or not task.get("id") or task.get("status") == "done":
            continue
        for def_id in sorted(set(_DEF_ID_RE.findall(_task_text(task)))):
            if def_id in open_def_ids:
                continue
            archive_state = archive.get(def_id)
            if archive_state and archive_state.lower().startswith("resolved"):
                add(
                    "open-task-resolved-def",
                    "warning",
                    def_id,
                    task.get("title") or task["id"],
                    f"Open task '{task['id']}' references a DEF that is already resolved in the archive.",
                    task_ids=[task["id"]],
                )

    expected_count = _deferred_index_count()
    if expected_count is not None and expected_count != len(items):
        add(
            "count-mismatch",
            "error",
            "docs/deferred.md",
            "Deferred index count",
            f"docs/deferred.md says {expected_count} open items; open.md has {len(items)}.",
        )

    for row in _roadmap_ledger_rows():
        if "in progress" not in row["status"].lower():
            continue
        for branch in re.findall(r"`([^`]+)`", row["branch"]):
            if branch == "main" or "/" not in branch:
                continue
            if _branch_merged(branch):
                add(
                    "roadmap-drift",
                    "warning",
                    f"phase-{row['phase']}",
                    f"Roadmap phase {row['phase']}",
                    f"The ledger says 'in progress' on `{branch}`, but that branch is merged into main.",
                )

    issues, issue_error = load_issues()
    for issue in issues:
        if not isinstance(issue, dict) or issue.get("number") is None:
            continue
        task_id = _issue_covered_by_task(issue, tasks)
        if task_id:
            add(
                "issue-covered",
                "info",
                f"#{issue['number']}",
                issue.get("title") or "",
                f"Open issue #{issue['number']} is referenced by queue task '{task_id}'.",
                task_ids=[task_id],
            )

    severity_counts = {"error": 0, "warning": 0, "info": 0}
    for finding in findings:
        severity_counts[finding["severity"]] = severity_counts.get(finding["severity"], 0) + 1

    report = {
        "generated_at": now.isoformat().replace("+00:00", "Z"),
        "summary": {
            "open_defs": len(items),
            "covered_defs": len(covered),
            "stale_defs": len(stale),
            "candidate_links": len(candidates),
            "unlinked_defs": len(items) - len(covered) - len(stale),
            "findings": len(findings),
            "errors": severity_counts["error"],
            "warnings": severity_counts["warning"],
            "info": severity_counts["info"],
            "issues_error": issue_error,
        },
        "findings": findings,
        "reconciliation": {
            "covered": covered,
            "stale": stale,
            "candidates": candidates,
        },
    }
    try:
        SCAN_REPORT_PATH.parent.mkdir(parents=True, exist_ok=True)
        tmp = SCAN_REPORT_PATH.with_suffix(".json.tmp")
        tmp.write_text(
            json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
        )
        os.replace(tmp, SCAN_REPORT_PATH)
    except OSError:
        pass
    return report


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
    reconcile_deferred(deferred["items"], tasks)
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
        group = _deferred_status_group(state)
        link_state = entry.get("link_state", "open")
        linked_tasks = entry.get("linked_tasks") or []
        reconcile_label = None
        if link_state == "covered":
            ids = [l["id"] for l in linked_tasks if l["status"] not in ("done", "missing")]
            reconcile_label = "Covered by " + ", ".join(ids)
        elif link_state == "stale":
            ids = [l["id"] for l in linked_tasks if l["status"] == "done"]
            reconcile_label = "Stale: " + ", ".join(ids) + " done"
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
                "link_state": link_state,
                "linked_tasks": linked_tasks,
                "reconciled": bool(entry.get("reconciled")),
                "reconcile_label": reconcile_label,
                "detail": {
                    "function": fields.get("function"),
                    "needed": fields.get("needed"),
                    "draft": fields.get("draft"),
                    "detail": detail_path,
                    "found_by": fields.get("found by"),
                    "observed": fields.get("observed"),
                    "expected": fields.get("expected"),
                    "task": fields.get("task"),
                    "linked_tasks": linked_tasks,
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
# Consolidation job (proposal-only; the dashboard never mutates the queue)
# --------------------------------------------------------------------------

_consolidate_lock = threading.Lock()
_consolidate_proc = None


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


def start_consolidation() -> dict:
    """Start scripts/backlog-consolidate.ps1 in the background (proposal-only)."""
    global _consolidate_proc
    with _consolidate_lock:
        if _consolidate_proc is not None and _consolidate_proc.poll() is None:
            return {
                "started": False,
                "running": True,
                "pid": _consolidate_proc.pid,
                "error": "a consolidation is already running",
            }
        if not CONSOLIDATE_SCRIPT.exists():
            return {"started": False, "error": f"script not found: {CONSOLIDATE_SCRIPT}"}
        pwsh = shutil.which("pwsh") or shutil.which("powershell")
        if not pwsh:
            return {"started": False, "error": "pwsh was not found on PATH"}
        QUEUE_DIR.mkdir(parents=True, exist_ok=True)
        cmd = [
            pwsh,
            "-NoProfile",
            "-NonInteractive",
            "-File",
            str(CONSOLIDATE_SCRIPT),
            "-QueuePath",
            str(TASKS_PATH),
        ]
        creationflags = 0
        if os.name == "nt":
            creationflags = getattr(subprocess, "CREATE_NO_WINDOW", 0) | getattr(
                subprocess, "CREATE_NEW_PROCESS_GROUP", 0
            )
        # The script owns backlog-consolidate.log; capture any pwsh-level
        # output (startup errors) in a separate .out file.
        try:
            CONSOLIDATE_LOG_PATH.write_text("", encoding="utf-8")
        except OSError:
            pass
        log = open(CONSOLIDATE_OUT_PATH, "w", encoding="utf-8")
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
        _consolidate_proc = proc
        started_at = _now().isoformat().replace("+00:00", "Z")
        _write_json_atomic(
            CONSOLIDATE_STATUS_PATH,
            {
                "state": "running",
                "pid": proc.pid,
                "started_at": started_at,
                "finished_at": None,
                "exit_code": None,
                "proposal_path": None,
                "report_path": None,
                "log_path": str(CONSOLIDATE_LOG_PATH),
            },
        )
        return {
            "started": True,
            "running": True,
            "pid": proc.pid,
            "log_path": str(CONSOLIDATE_LOG_PATH),
        }


def consolidate_status() -> dict:
    global _consolidate_proc
    status = _read_json_file(CONSOLIDATE_STATUS_PATH) or {}
    with _consolidate_lock:
        proc = _consolidate_proc
        if proc is not None:
            code = proc.poll()
            if code is None:
                status.update({"state": "running", "running": True, "pid": proc.pid})
            else:
                _consolidate_proc = None
                if status.get("state") in (None, "running"):
                    status["state"] = "done" if code == 0 else "failed"
                status["exit_code"] = code
                status["running"] = False
                if not status.get("finished_at"):
                    status["finished_at"] = _now().isoformat().replace("+00:00", "Z")
                _write_json_atomic(CONSOLIDATE_STATUS_PATH, status)
        else:
            state = status.get("state") or "idle"
            status["state"] = state
            if state == "running":
                pid = status.get("pid")
                if not (isinstance(pid, int) and _pid_alive(pid)):
                    status["state"] = "failed"
                    status["running"] = False
                    status["error"] = "consolidation process is no longer running"
                    _write_json_atomic(CONSOLIDATE_STATUS_PATH, status)
                else:
                    status["running"] = True
            else:
                status["running"] = False
    tail = _tail_text(CONSOLIDATE_LOG_PATH)
    if not tail:
        tail = _tail_text(CONSOLIDATE_OUT_PATH)
    status["log_tail"] = tail
    status["log_path"] = str(CONSOLIDATE_LOG_PATH)
    return status


def groom_status() -> dict:
    """Return the last scan report and the consolidation job status."""
    return {
        "scan": _read_json_file(SCAN_REPORT_PATH),
        "consolidate": consolidate_status(),
    }


def start_groom() -> dict:
    """Run the deterministic scan, then start the consolidation proposal."""
    scan = None
    scan_error = None
    try:
        scan = scan_backlog()
    except Exception as exc:  # noqa: BLE001
        scan_error = str(exc)
    result = start_consolidation()
    result["scan"] = scan
    if scan_error:
        result["scan_error"] = scan_error
    return result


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
        elif path == "/api/consolidate/status":
            self._send_json(200, consolidate_status())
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
        if path == "/api/consolidate":
            if not self._action_allowed("consolidate"):
                return
            result = start_consolidation()
            if not result.get("started") and not result.get("running"):
                self._send_json(409, result)
                return
            self._send_json(202 if result.get("started") else 200, result)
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
                    "goal": "Unrelated goal",
                },
                {
                    "id": "candidate-task",
                    "title": "Candidate task",
                    "status": "pending",
                    "goal": "Unrelated goal",
                },
                {
                    "id": "issue-task",
                    "title": "Issue task",
                    "status": "pending",
                    "goal": "Track #42",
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
            "Open items: 99 in `docs/deferred/open.md`.\n", encoding="utf-8"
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
                "count-mismatch",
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
        by_id = {
            item["id"]: item for item in backlog["items"] if item["source"] == "deferred"
        }
        check(
            "alpha covered",
            by_id["DEF-2026-12-01-alpha-issue"]["link_state"] == "covered"
            and by_id["DEF-2026-12-01-alpha-issue"]["reconciled"]
            and by_id["DEF-2026-12-01-alpha-issue"]["reconcile_label"]
            == "Covered by open-task",
            str(by_id["DEF-2026-12-01-alpha-issue"].get("reconcile_label")),
        )
        check(
            "gamma covered by field",
            by_id["DEF-2026-12-01-gamma-issue"]["link_state"] == "covered"
            and by_id["DEF-2026-12-01-gamma-issue"]["detail"]["task"] == "field-task",
        )
        check(
            "candidate covered",
            by_id["DEF-2026-12-01-candidate-task"]["link_state"] == "covered",
        )
        check(
            "beta stale",
            by_id["DEF-2026-12-01-beta-issue"]["link_state"] == "stale"
            and by_id["DEF-2026-12-01-beta-issue"]["reconcile_label"]
            == "Stale: done-task done",
            str(by_id["DEF-2026-12-01-beta-issue"].get("reconcile_label")),
        )
        check(
            "delta open",
            by_id["DEF-2026-12-01-delta-issue"]["link_state"] == "open"
            and not by_id["DEF-2026-12-01-delta-issue"]["reconciled"],
        )
        check(
            "epsilon open",
            by_id["DEF-2026-12-01-epsilon-issue"]["link_state"] == "open",
        )

        status = consolidate_status()
        check("consolidate idle", status.get("state") == "idle" and not status.get("running"))
        groom = groom_status()
        check(
            "groom status",
            groom["scan"] is not None
            and groom["scan"]["summary"] == summary
            and groom["consolidate"].get("state") == "idle",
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
