import json
import os
import subprocess
from pathlib import Path

# Reviewed upstream CC Switch v4.0.60. Update only after reviewing an upstream merge.
UPSTREAM = "4e9fb3075fa6bd495bbe9da040d85c5f4272f38b"
NONBLOCKING_SAST = {"info", "informational", "low", "medium"}


def git(*args):
    return subprocess.check_output(["git", *args])


def upstream_commit(commit):
    if not isinstance(commit, str) or len(commit) != 40 or any(c not in "0123456789abcdef" for c in commit):
        return False
    return subprocess.run(
        ["git", "merge-base", "--is-ancestor", commit, UPSTREAM],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    ).returncode == 0


def is_upstream(finding, kind):
    location = finding.get("location", {})
    if kind == "secret_detection":
        # Secret Detection includes historical commits. A custom commit
        # containing an upstream-looking secret must still block.
        return upstream_commit(location.get("commit", {}).get("sha"))
    path = location.get("file")
    if not isinstance(path, str) or not path:
        return False
    # A modified file remains in scope, including alerts spanning old/new code.
    # Exempt only byte-identical upstream files.
    try:
        return git("show", UPSTREAM + ":" + path) == git("show", "HEAD:" + path)
    except subprocess.CalledProcessError:
        return False


def main():
    revision = os.environ["CI_COMMIT_SHA"]
    if git("rev-parse", "HEAD").decode().strip() != revision or not upstream_commit(UPSTREAM) or subprocess.run(["git", "merge-base", "--is-ancestor", UPSTREAM, revision]).returncode != 0:
        raise ValueError("Missing verified upstream history")
    summary = {"revision": revision, "upstream": UPSTREAM, "gitlab": {}}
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
            if is_upstream(finding, kind):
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
