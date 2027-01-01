#!/usr/bin/env python3
"""Deterministic backlog reconciliation scan for flex-odbc.

Reads the tracking item store (`docs/tracking/items/<YYYY-MM>/*.md`), the
roadmap ledger, and the local task queue (`.local/queue/tasks.json`), and
writes a JSON report. It is read-only except for the report file; it never
edits the queue or `docs/`.

The dashboard imports this module; the backlog audit runs it as a CLI:

    python tools/backlog-dashboard/backlog_scan.py \
        --root <worktree> --queue <primary>/.local/queue/tasks.json \
        --out <primary>/.local/queue/backlog-scan.json \
        --base origin/main --no-issues

Stdlib only (Python 3.10+).
"""

from __future__ import annotations

import argparse
import datetime as dt
import json
import os
import re
import subprocess
import sys
from pathlib import Path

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


def _now() -> dt.datetime:
    return dt.datetime.now(dt.timezone.utc)


def _find_primary_root(start: Path) -> Path:
    """Return the checkout that owns .local/queue (the primary checkout)."""
    here = start.resolve()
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
                candidate / "docs" / "tracking" / "items"
            ).exists():
                return candidate
    except Exception:  # noqa: BLE001 - fall back to the script's checkout
        pass
    return here


def _github_heading_slug(heading: str) -> str:
    """Return the anchor GitHub generates for a Markdown heading."""
    text = re.sub(r"<[^>]+>", "", heading.strip().lower())
    text = re.sub(r"[^\w\- ]", "", text, flags=re.UNICODE)
    return text.replace(" ", "-")


def _resolve_detail_anchors(root: Path, items: list[dict]) -> None:
    """Point each Detail anchor at the archive heading's GitHub slug.

    The written Detail string is preserved on each item as ``detail_written``
    and whether the target file has a ``### <ID> — ...`` heading for the item
    is recorded as ``detail_heading_present`` so the scan validates the
    written anchor rather than the in-memory resolution.
    """
    headings_by_path: dict[str, dict[str, str]] = {}
    for item in items:
        detail = (item["fields"].get("detail") or "").strip().strip("`").strip()
        item["detail_written"] = detail
        item["detail_heading_present"] = False
        if not detail:
            continue
        path_part, _, anchor = detail.partition("#")
        if not anchor or "://" in path_part:
            continue
        headings = headings_by_path.get(path_part)
        if headings is None:
            headings = {}
            try:
                target = root / path_part
                for line in target.read_text(encoding="utf-8").splitlines():
                    if line.startswith("### "):
                        heading = line[4:].strip()
                        item_id = heading.split(" — ")[0].strip()
                        headings[item_id] = _github_heading_slug(heading)
            except OSError:
                pass
            headings_by_path[path_part] = headings
        item["detail_heading_present"] = item["id"] in headings
        resolved = headings.get(item["id"])
        if resolved:
            item["fields"]["detail"] = f"{path_part}#{resolved}"


def load_tasks(queue_path: Path) -> dict:
    if not queue_path.exists():
        return {"tasks": [], "updated_at": None, "error": "tasks.json not found"}
    try:
        data = json.loads(queue_path.read_text(encoding="utf-8"))
        return {
            "tasks": data.get("tasks", []) if isinstance(data, dict) else [],
            "updated_at": data.get("updated_at") if isinstance(data, dict) else None,
            "error": None,
        }
    except Exception as exc:  # noqa: BLE001 - surface any parse error
        return {"tasks": [], "updated_at": None, "error": str(exc)}


_TERMINAL_STATES = {"resolved", "wontfix"}


def _parse_tracking_item(path: Path) -> dict | None:
    """Parse one tracking item file; return None when it is not an item."""
    try:
        text = path.read_text(encoding="utf-8")
    except OSError:
        return None
    text = text.replace("\r\n", "\n")
    lines = text.split("\n")
    if len(lines) < 3 or lines[0].strip() != "---":
        return None
    end = -1
    for i in range(1, len(lines)):
        if lines[i].strip() == "---":
            end = i
            break
    if end < 0:
        return None
    frontmatter: dict[str, str] = {}
    for line in lines[1:end]:
        if not line.strip():
            continue
        colon = line.find(":")
        if colon < 1:
            continue
        frontmatter[line[:colon].strip().lower()] = line[colon + 1:].strip()
    body_lines = lines[end + 1:]
    start = 0
    while start < len(body_lines) and not body_lines[start].strip():
        start += 1
    stop = len(body_lines) - 1
    while stop >= start and not body_lines[stop].strip():
        stop -= 1
    body = "\n".join(body_lines[start:stop + 1]) if stop >= start else ""
    fields: dict[str, str] = {}
    for line in body_lines:
        match = re.match(r"^- ([A-Za-z ]+):\s*(.*)$", line)
        if match:
            fields[match.group(1).strip().lower()] = match.group(2).strip()
    state = frontmatter.get("status_text") or frontmatter.get("state", "")
    return {
        "id": frontmatter.get("id", ""),
        "kind": frontmatter.get("kind", ""),
        "state": state,
        "raw_state": frontmatter.get("state", ""),
        "title": frontmatter.get("title", ""),
        "fields": fields,
        "body": body,
        "path": path,
    }


def _load_tracking_items(root: Path) -> list[dict]:
    items_dir = root / "docs" / "tracking" / "items"
    if not items_dir.is_dir():
        return []
    items: list[dict] = []
    for path in sorted(items_dir.glob("*/*.md")):
        item = _parse_tracking_item(path)
        if item is not None and item["id"]:
            items.append(item)
    return items


def load_deferred(root: Path) -> dict:
    items_dir = root / "docs" / "tracking" / "items"
    if not items_dir.is_dir():
        return {"items": [], "error": "docs/tracking/items not found"}
    try:
        all_items = _load_tracking_items(root)
    except Exception as exc:  # noqa: BLE001
        return {"items": [], "error": str(exc)}
    items = [
        {
            "id": item["id"],
            "title": item["title"],
            "state": item["state"],
            "fields": item["fields"],
        }
        for item in all_items
        if item["kind"] == "def" and item["raw_state"] not in _TERMINAL_STATES
    ]
    _resolve_detail_anchors(root, items)
    return {"items": items, "error": None}


def _task_text(task: dict) -> str:
    parts = [task.get("goal"), task.get("notes"), task.get("title")]
    closes = task.get("closes")
    if isinstance(closes, list):
        parts.append(" ".join(str(c) for c in closes if c))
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


def _task_closes(task: dict) -> list[str]:
    closes = task.get("closes")
    if not isinstance(closes, list):
        return []
    return [str(c).strip() for c in closes if str(c).strip()]


def reconcile_deferred(deferred_items: list[dict], tasks: list[dict]) -> None:
    """Annotate each deferred item with its queue-task links and link state.

    Explicit links come from a `- Task: <id>` field on the DEF entry, from a
    task's `closes` array, and from DEF ids named in a task's
    goal/notes/title. A conservative candidate match (every significant token
    of the task id appears in the DEF id) covers tasks that implement a DEF
    without naming its id.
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
        closes = set(_task_closes(task))
        text = _task_text(task)
        for def_id in open_ids:
            if def_id in closes:
                links_by_def[def_id].append(
                    {
                        "id": task["id"],
                        "status": task.get("status") or "pending",
                        "source": "task-closes",
                    }
                )
            elif def_id in text:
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


def load_archive_entries(root: Path) -> list[dict]:
    """Return every DEF tracking item with its id, state, path, and body."""
    entries: list[dict] = []
    for item in _load_tracking_items(root):
        if item["kind"] != "def":
            continue
        entries.append(
            {
                "id": item["id"],
                "state": item["state"],
                "path": item["path"],
                "body": item["body"],
            }
        )
    return entries


def _roadmap_ledger_rows(roadmap_path: Path) -> list[dict]:
    try:
        lines = roadmap_path.read_text(encoding="utf-8").splitlines()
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


def _branch_merged(root: Path, branch: str, base_ref: str) -> bool:
    if not branch:
        return False
    try:
        proc = subprocess.run(
            ["git", "-C", str(root), "merge-base", "--is-ancestor", branch, base_ref],
            capture_output=True,
            text=True,
            timeout=10,
        )
        return proc.returncode == 0
    except Exception:  # noqa: BLE001
        return False


def _base_commit(root: Path, base_ref: str) -> str | None:
    try:
        proc = subprocess.run(
            ["git", "-C", str(root), "rev-parse", "--short", base_ref],
            capture_output=True,
            text=True,
            timeout=10,
        )
        if proc.returncode == 0 and proc.stdout.strip():
            return proc.stdout.strip().splitlines()[0]
    except Exception:  # noqa: BLE001
        pass
    return None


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


def load_issues(root: Path) -> tuple[list, str | None]:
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
            cwd=str(root),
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
        return data, None
    except Exception as exc:  # noqa: BLE001 - gh is optional
        return [], str(exc)[:200]


def _age_days(def_id: str, now: dt.datetime) -> float | None:
    match = re.match(r"DEF-(\d{4})-(\d{2})-(\d{2})-", def_id)
    if not match:
        return None
    try:
        created = dt.datetime(
            int(match.group(1)), int(match.group(2)), int(match.group(3)),
            tzinfo=dt.timezone.utc,
        )
    except ValueError:
        return None
    return round(max(0.0, (now - created).total_seconds() / 86400.0), 1)


def scan_backlog(
    root: Path,
    queue_path: Path,
    out_path: Path,
    base_ref: str = "origin/main",
    include_issues: bool = True,
    issues: list | None = None,
    issue_error: str | None = None,
) -> dict:
    """Run the deterministic reconciliation scan and write the local report."""
    now = _now()
    root = root.resolve()
    tracking_dir = root / "docs" / "tracking" / "items"
    deferred_path = tracking_dir
    archive_dir = tracking_dir
    roadmap_path = root / "docs" / "roadmap.md"

    tasks_data = load_tasks(queue_path)
    tasks = tasks_data["tasks"]
    deferred = load_deferred(root)
    items = deferred["items"]
    reconcile_deferred(items, tasks)
    archive_entries = load_archive_entries(root)
    archive = {entry["id"]: entry["state"] for entry in archive_entries}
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
                + ". Close the item in docs/tracking/items/ and regenerate the views, or record why it is a follow-up.",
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
                f"The item status is '{archive_state}' but it is still non-terminal.",
            )
        if archive_state is None:
            add(
                "missing-archive",
                "warning",
                item["id"],
                item["title"],
                "The open item has no entry in docs/tracking/items/.",
            )
        detail = item.get("detail_written")
        if detail is None:
            detail = (item["fields"].get("detail") or "").strip().strip("`").strip()
        if detail:
            path_part, _, anchor = detail.partition("#")
            def_id = item["id"]
            id_only = def_id.lower()
            if anchor != id_only:
                add(
                    "stale-detail-anchor",
                    "warning",
                    item["id"],
                    item["title"],
                    f"The Detail anchor '{anchor}' is not the id-only anchor '{id_only}'.",
                )
            elif not (root / path_part).exists():
                add(
                    "stale-detail-anchor",
                    "warning",
                    item["id"],
                    item["title"],
                    f"The Detail path '{path_part}' does not exist.",
                )
            elif not item.get("detail_heading_present"):
                add(
                    "stale-detail-anchor",
                    "warning",
                    item["id"],
                    item["title"],
                    f"The Detail path '{path_part}' has no heading for '{def_id}'.",
                )

    # Store integrity: duplicate ids, and non-terminal entries that are absent
    # from the open DEF set.
    open_def_ids = {item["id"] for item in items}
    seen_archive: dict[str, int] = {}
    for entry in archive_entries:
        seen_archive[entry["id"]] = seen_archive.get(entry["id"], 0) + 1
    for def_id, count in sorted(seen_archive.items()):
        if count > 1:
            add(
                "duplicate-def",
                "error",
                def_id,
                def_id,
                f"The DEF id appears {count} times in docs/tracking/items/.",
            )
    for entry in archive_entries:
        state = entry["state"].strip().lower()
        if not re.match(r"^open\b", state):
            continue
        if entry["id"] not in open_def_ids:
            add(
                "archive-open-not-in-open",
                "warning",
                entry["id"],
                entry["id"],
                f"The item status is '{entry['state']}' but it is not a non-terminal DEF item.",
            )

    # Open tasks that reference a DEF id that is no longer open.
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
                    f"Open task '{task['id']}' references a DEF that is already resolved in docs/tracking/items/.",
                    task_ids=[task["id"]],
                )

    for row in _roadmap_ledger_rows(roadmap_path):
        if "in progress" not in row["status"].lower():
            continue
        for branch in re.findall(r"`([^`]+)`", row["branch"]):
            if branch == "main" or "/" not in branch:
                continue
            if _branch_merged(root, branch, base_ref):
                add(
                    "roadmap-drift",
                    "warning",
                    f"phase-{row['phase']}",
                    f"Roadmap phase {row['phase']}",
                    f"The ledger says 'in progress' on `{branch}`, but that branch is merged into {base_ref}.",
                )

    if include_issues:
        if issues is None:
            issues, issue_error = load_issues(root)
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
    else:
        issue_error = None

    severity_counts = {"error": 0, "warning": 0, "info": 0}
    for finding in findings:
        severity_counts[finding["severity"]] = severity_counts.get(finding["severity"], 0) + 1

    report = {
        "generated_at": now.isoformat().replace("+00:00", "Z"),
        "base_ref": base_ref,
        "base_commit": _base_commit(root, base_ref),
        "inputs": {
            "root": str(root),
            "queue": str(queue_path),
            "deferred": str(deferred_path),
            "archive": str(archive_dir),
            "roadmap": str(roadmap_path),
        },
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
        "items": [
            {
                "id": item["id"],
                "title": item["title"],
                "state": item["state"],
                "link_state": item["link_state"],
                "age_days": _age_days(item["id"], now),
                "linked_tasks": item.get("linked_tasks") or [],
            }
            for item in items
        ],
    }
    try:
        out_path.parent.mkdir(parents=True, exist_ok=True)
        tmp = out_path.with_suffix(".json.tmp")
        tmp.write_text(
            json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
        )
        os.replace(tmp, out_path)
    except OSError:
        pass
    return report


def run_self_tests() -> int:
    import tempfile

    failures: list[str] = []

    def check(name: str, condition: bool, detail: str = "") -> None:
        if not condition:
            failures.append(f"{name}: {detail}" if detail else name)

    with tempfile.TemporaryDirectory(prefix="backlog-scan-selftest-") as tmp:
        root = Path(tmp)
        queue_dir = root / ".local" / "queue"
        queue_dir.mkdir(parents=True)
        items_dir = root / "docs" / "tracking" / "items" / "2026-12"
        items_dir.mkdir(parents=True)

        def write_item(item_id, state, status_text, title, body_lines):
            text = "\n".join(
                [
                    "---",
                    f"id: {item_id}",
                    "kind: def",
                    f"state: {state}",
                    f"status_text: {status_text}",
                    f"title: {title}",
                    "date: 2026-12-01",
                    "track: odbc",
                    "---",
                    "",
                    *body_lines,
                    "",
                ]
            )
            (items_dir / f"{item_id}.md").write_text(text, encoding="utf-8")

        tasks = {
            "updated_at": "2026-12-21T00:00:00Z",
            "tasks": [
                {"id": "open-task", "title": "Open task", "status": "pending",
                 "goal": "Fix DEF-2026-12-01-alpha-issue"},
                {"id": "done-task", "title": "Done task", "status": "done",
                 "goal": "Fix DEF-2026-12-01-beta-issue"},
                {"id": "field-task", "title": "Field task", "status": "claimed",
                 "goal": "Unrelated goal"},
                {"id": "candidate-task", "title": "Candidate task", "status": "pending",
                 "goal": "Unrelated goal"},
                {"id": "closes-task", "title": "Closes task", "status": "pending",
                 "goal": "Unrelated goal", "closes": ["DEF-2026-12-01-eta-issue"]},
            ],
        }
        (queue_dir / "tasks.json").write_text(json.dumps(tasks), encoding="utf-8")
        write_item(
            "DEF-2026-12-01-alpha-issue", "open", "open", "Alpha",
            [
                "- Function: SQLAlpha",
                "- Detail: `docs/tracking/archive.md#def-2026-12-01-alpha-issue`",
            ],
        )
        write_item(
            "DEF-2026-12-01-beta-issue", "open", "open", "Beta",
            [
                "- Function: SQLBeta",
                "- Detail: `docs/tracking/archive.md#def-2026-12-01-beta-issue--beta--open`",
            ],
        )
        write_item(
            "DEF-2026-12-01-gamma-issue", "open", "open", "Gamma",
            ["- Function: SQLGamma", "- Task: field-task"],
        )
        write_item(
            "DEF-2026-12-01-delta-issue", "open", "open", "Delta",
            [
                "- Function: SQLDelta",
                "- Task: ghost-task",
                "- Detail: `docs/tracking/archive-2025-01.md#def-2026-12-01-delta-issue`",
            ],
        )
        write_item(
            "DEF-2026-12-01-epsilon-issue", "open", "open", "Epsilon",
            [
                "- Function: SQLEpsilon",
                "- Detail: `docs/tracking/archive.md#def-2026-12-01-epsilon-issue`",
            ],
        )
        write_item(
            "DEF-2026-12-01-zeta-issue", "resolved", "resolved (2026-12-02)", "Zeta",
            ["- Function: SQLZeta"],
        )
        write_item(
            "DEF-2026-12-01-candidate-task", "open", "open", "Candidate",
            ["- Function: SQLCandidate"],
        )
        write_item(
            "DEF-2026-12-01-eta-issue", "open", "open", "Eta",
            ["- Function: SQLEta"],
        )
        write_item(
            "DEF-2026-12-01-orphan-issue", "open", "open", "Orphan",
            ["- Function: SQLOrphan"],
        )
        (root / "docs" / "tracking" / "archive.md").write_text(
            "### DEF-2026-12-01-alpha-issue — Alpha — open\n"
            "### DEF-2026-12-01-beta-issue — Beta — open\n"
            "### DEF-2026-12-01-gamma-issue — Gamma — open\n"
            "### DEF-2026-12-01-delta-issue — Delta — open\n"
            "### DEF-2026-12-01-zeta-issue — Zeta — resolved (2026-12-02)\n"
            "### DEF-2026-12-01-candidate-task — Candidate — open\n"
            "### DEF-2026-12-01-eta-issue — Eta — open\n"
            "### DEF-2026-12-01-orphan-issue — Orphan — open\n",
            encoding="utf-8",
        )
        (root / "docs" / "roadmap.md").write_text(
            "## Ledger\n\n| Phase | Status | Branch | Deferred |\n"
            "| --- | --- | --- | --- |\n"
            "| 12 | in progress (`feat/x`) | `feat/x` | none |\n",
            encoding="utf-8",
        )
        report = scan_backlog(
            root, queue_dir / "tasks.json", queue_dir / "backlog-scan.json",
            base_ref="HEAD", include_issues=False,
        )
        summary = report["summary"]
        check("open defs", summary["open_defs"] == 8, str(summary))
        check("covered defs", summary["covered_defs"] == 4, str(summary))
        check("stale defs", summary["stale_defs"] == 1, str(summary))
        check("candidate links", summary["candidate_links"] == 1, str(summary))
        check("unlinked defs", summary["unlinked_defs"] == 3, str(summary))
        kinds = sorted(f["kind"] for f in report["findings"])
        check(
            "finding kinds",
            kinds == [
                "candidate-link",
                "missing-task",
                "stale-def",
                "stale-detail-anchor",
                "stale-detail-anchor",
                "stale-detail-anchor",
            ],
            str(kinds),
        )
        stale_detail_ids = sorted(
            f["id"] for f in report["findings"] if f["kind"] == "stale-detail-anchor"
        )
        check(
            "stale detail anchor ids",
            stale_detail_ids == [
                "DEF-2026-12-01-beta-issue",
                "DEF-2026-12-01-delta-issue",
                "DEF-2026-12-01-epsilon-issue",
            ],
            str(stale_detail_ids),
        )
        deferred = load_deferred(root)
        alpha = next(
            (item for item in deferred["items"] if item["id"] == "DEF-2026-12-01-alpha-issue"),
            None,
        )
        check(
            "alpha detail resolves in memory",
            alpha is not None
            and alpha["fields"].get("detail")
            == "docs/tracking/archive.md#def-2026-12-01-alpha-issue--alpha--open",
            str(alpha),
        )
        written_item = (items_dir / "DEF-2026-12-01-alpha-issue.md").read_text(encoding="utf-8")
        check(
            "alpha written anchor stays id-only",
            "- Detail: `docs/tracking/archive.md#def-2026-12-01-alpha-issue`"
            in written_item,
        )
        check("scan report written", (queue_dir / "backlog-scan.json").exists())
        check("base commit key present", "base_commit" in report)
        check("items recorded", len(report["items"]) == 8)

    if failures:
        for failure in failures:
            print(f"FAIL: {failure}", file=sys.stderr)
        return 1
    print("backlog-scan self-test: ok")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Deterministic flex-odbc backlog scan")
    parser.add_argument("--root", help="checkout root to read (default: primary checkout)")
    parser.add_argument("--queue", help="tasks.json path (default: <root>/.local/queue/tasks.json)")
    parser.add_argument("--out", help="report path (default: <root>/.local/queue/backlog-scan.json)")
    parser.add_argument("--base", default="origin/main", help="base ref for roadmap drift (default: origin/main)")
    parser.add_argument("--no-issues", action="store_true", help="skip the gh issue lookup (offline)")
    parser.add_argument("--self-test", action="store_true", help="run built-in tests and exit")
    args = parser.parse_args()
    if args.self_test:
        return run_self_tests()
    root = Path(args.root).resolve() if args.root else _find_primary_root(Path(__file__).resolve().parents[2])
    queue_path = Path(args.queue).resolve() if args.queue else root / ".local" / "queue" / "tasks.json"
    out_path = Path(args.out).resolve() if args.out else root / ".local" / "queue" / "backlog-scan.json"
    report = scan_backlog(
        root, queue_path, out_path, base_ref=args.base, include_issues=not args.no_issues
    )
    print(json.dumps(report["summary"], indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
