#!/bin/sh
# Run from the repo root after building src/lxask/_core.abi3.so. Only the result
# directory is writable. Neither the model, user history nor git checkout is mounted.
set -eu
tasks=${1:?task file stem}
commands=${2:?prediction file stem under runs}
name=${3:?result name}
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
# Some tasks are about zip files, and the plain image has no zip: they would fail
# whatever the command.
docker build -q -t lxask-judge - >/dev/null <<'IMAGE'
FROM python:3.12-trixie
RUN apt-get update -qq && apt-get install -y -qq --no-install-recommends zip unzip cpio rsync gawk bc tree jq >/dev/null
IMAGE
docker run --rm --init --network none --pids-limit 128 --memory 768m \
    -e LXASK_ALLOW_EXEC=1 -e PYTHONDONTWRITEBYTECODE=1 -e PYTHONPATH=/work/src \
    -v "$PWD/scripts:/work/scripts:ro" -v "$PWD/src:/work/src:ro" \
    -v "$PWD/evalsets/$tasks.jsonl:/tasks.jsonl:ro" \
    -v "$PWD/runs/$commands.jsonl:/commands.jsonl:ro" -v "$out:/work/runs" \
    lxask-judge python /work/scripts/exec_eval.py --commands /commands.jsonl --tasks /tasks.jsonl --name "$name"
cp "$out/$name.jsonl" "$out/$name.summary.json" runs/
