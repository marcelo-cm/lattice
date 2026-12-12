"""Exercise the documented replay workflow without opening a personal library."""
from copy import deepcopy
import json
import os
import re
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory


def check(folder):
    env = dict(os.environ, HOME=str(folder), LATTICE_DB=str(folder / "test.sqlite3"),
               LATTICE_CONFIG=str(folder / "config.json"))

    def run(*args, commands=""):
        return subprocess.run(
            ["target/debug/lattice", *args], input=commands, capture_output=True,
            text=True, env=env, check=True, timeout=15,
        ).stdout

    guide = Path("docs/features/set-import/README.md").read_text()
    doc = json.loads(guide.split("```json", 1)[1].split("```", 1)[0])
    entry, = doc["entries"]
    doc["entries"] = []
    for n in range(1, 4):
        step = deepcopy(entry)
        step.update(key=f"e0{n}", marker_ms=n * 1000)
        step["candidates"][step["selected"]]["title"] = f"Track {n}"
        doc["entries"].append(step)
    path = folder / "set.json"
    path.write_text(json.dumps(doc))
    result = json.loads(run("sets", "import", str(path)))
    replay = ("session", "replay", str(result["id"]))
    commands = "seek 2\nnext\nrestart\nquit\n"
    frames = [json.loads(line) for line in run(*replay, commands=commands).splitlines()]
    positions = [1, 2, 3, 1]
    if [frame["position"] for frame in frames] != positions:
        raise ValueError("session replay: expected initial, seek, next and restart frames")
    for frame, n in zip(frames, positions):
        if (frame["entry_key"], frame["current"]["track"]["title"]) != (f"e0{n}", f"Track {n}"):
            raise ValueError(f"session replay: wrong source or track at position {n}")
    terminal = run(*replay, "--format", "terminal", commands=commands)
    shown = re.findall(r"(?m)^\s*(\d+)/3\b.*?Track (\d+)", terminal)
    if shown != [(str(n), str(n)) for n in positions]:
        raise ValueError("session replay: terminal and JSON disagree on selected tracks")


if __name__ == "__main__":
    with TemporaryDirectory() as temp:
        check(Path(temp))
