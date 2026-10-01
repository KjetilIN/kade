#!/usr/bin/env bash
# Creates (or updates) the labels used by the agent pipeline.
set -euo pipefail

REPO="${REPO:-KjetilIN/kade}"

gh label create "agent" --repo "$REPO" --force --color "5319E7" --description "Trigger the OpenCode agent"
gh label create "agent:working" --repo "$REPO" --force --color "FBCA04" --description "Agent run in progress"
gh label create "agent:retry" --repo "$REPO" --force --color "F9D0C4" --description "Agent run parked; will be retried"
gh label create "agent:needs-info" --repo "$REPO" --force --color "D876E3" --description "Agent asked questions and stopped"
gh label create "agent:failed" --repo "$REPO" --force --color "B60205" --description "Agent failed repeatedly"
gh label create "needs-eyes" --repo "$REPO" --force --color "0E8A16" --description "Needs human review"
