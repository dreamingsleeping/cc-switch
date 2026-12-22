import hashlib
import json
import os
from pathlib import Path

# CC Switch v4.0.60, 4e9fb3075fa6bd495bbe9da040d85c5f4272f38b.
# The release maintainer approved these four upstream alerts. A source
# change, new line, or different analyzer rule requires a fresh review.
UPSTREAM_SAST = {
    "src-tauri/src/session_manager/hermes_wsl_reader.py": (
        "c253d01c41aa1e1e7401007f7baeb183f6033aa3111e3237b3825779f4f02fa9",
        "bandit.B608",
        (62, 70),
    ),
    "src/components/providers/forms/hooks/useManagedAuth.ts": (
        "f179e28532835d8641eccf6890124f9c9af2b54ba1d59459a9cb9c721c3494b6",
        "nodejs_scan.javascript-eval-rule-eval_nodejs",
        (235, 320),
    ),
}
NONBLOCKING_SAST = {"info", "informational", "low", "medium"}


def is_reviewed_upstream(finding):
    location = finding["location"]
    path = location.get("file")
    reviewed = UPSTREAM_SAST.get(path)
    if reviewed is None or finding.get("severity", "").lower() != "high":
        return False
    digest, rule, lines = reviewed
    if location.get("start_line") not in lines:
        return False
    if not any(
        item.get("type") == "semgrep_id" and item.get("value") == rule
        for item in finding["identifiers"]
    ):
        return False
    source = Path(path).read_bytes().replace(b"\r\n", b"\n")
    return hashlib.sha256(source).hexdigest() == digest


def main():
    summary = {"revision": os.environ["CI_COMMIT_SHA"], "gitlab": {}}
    for filename, kind in (
        ("gl-sast-report.json", "sast"),
        ("gl-secret-detection-report.json", "secret_detection"),
    ):
        report = json.loads(Path(filename).read_text(encoding="utf-8"))
        if report["scan"]["status"] != "success" or report["scan"]["type"] != kind:
            raise ValueError(f"Missing successful {kind} report")
        findings = report["vulnerabilities"]
        upstream_exempted = 0
        blocking = 0
        for finding in findings:
            severity = str(finding.get("severity") or "Unknown").lower()
            if kind == "sast" and severity in NONBLOCKING_SAST:
                continue
            if kind == "sast" and is_reviewed_upstream(finding):
                upstream_exempted += 1
            else:
                blocking += 1
        summary["gitlab"][kind] = {
            "findings": len(findings),
            "blocking": blocking,
            "upstream_exempted": upstream_exempted,
            "scan_status": "success",
        }

    task = Path(".scannerwork/report-task.txt").read_text(encoding="utf-8")
    props = dict(line.strip().split("=", 1) for line in task.splitlines() if "=" in line)
    if (
        props.get("projectKey") != os.environ["SONAR_PROJECT_KEY"]
        or props.get("serverUrl", "").rstrip("/") != os.environ["SONAR_HOST_URL"].rstrip("/")
        or not props.get("ceTaskId")
    ):
        raise ValueError("SonarQube report does not match this project")
    summary["sonar"] = {"ce_task": props["ceTaskId"], "quality_gate": "scanner_job_success"}
    summary["passed"] = not any(job["blocking"] for job in summary["gitlab"].values())
    Path("gate-summary.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(summary))
    return 0 if summary["passed"] else 3


if __name__ == "__main__":
    raise SystemExit(main())
