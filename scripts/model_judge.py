#!/usr/bin/env python3
"""Blind rating and judgement of a modeling benchmark campaign.

    packet  make a page for the rater without anything that tells the arms apart
    check   for the rater: is the packet the published one, and sign the ratings with it
    judge   apply the rules that were fixed before the first run
    seal    print the commitment to a hidden task, without its content
    verify  check hidden task files against the published commitments

The rules are in docs/modeling-benchmark.md. Exit codes: 0 done, 1 refused or not judged,
2 invalid arguments."""

import argparse
import html
import json
import math
from pathlib import Path
import random
import secrets
import statistics
import sys

import cv2

import model_bench as bench
import model_geometry as geometry

STAGES = ("silhouette", "clay", "lighting", "final")
OURS, BASELINE = "symplect3d", "blender"
PACKET = "packet.json"


class Refused(ValueError):
    """The input does not allow a fair packet or judgement."""


# --- Hidden tasks --------------------------------------------------------------------

def commitment(data):
    """One hash over the exact bytes of a task file. Its nonce stops guessing the content."""
    return bench.sha256(data)


def seal(path):
    task = geometry.load_task(path)
    if len(str(task.get("nonce", ""))) < 32:
        raise Refused(f'add a random "nonce" first, for example "{secrets.token_hex(16)}"')
    return {"label": "", "sha256": commitment(Path(path).read_bytes())}


# --- Blind packet --------------------------------------------------------------------

def stage_pictures(task, folder):
    """Pictures of one submission for every stage. Silhouette and Clay come from the harness."""
    evidence = geometry.load_evidence(folder)
    drawn = geometry.pictures(geometry.merge(evidence.objects.values()), task["views"],
                              task["size"]["final"])
    made = {"silhouette": [drawn[v["name"]]["silhouette"] for v in task["views"]],
            "clay": [drawn[v["name"]]["clay"] for v in task["views"]]}
    for stage in ("lighting", "final"):
        made[stage] = [evidence.images[v["name"], stage] for v in task["views"] if v.get("render")]
    return made


def make_packet(campaign, folder, shuffle=None):
    """Write the packet and, beside it, the key. Returns the hash of packet.json.

    packet.json holds the hash of every file of the folder. The ledger holds the same hashes and
    those of the key and of packet.json, so neither side can change what was rated.

    Every picture is encoded again, so it carries no metadata. Codes are random and differ
    between stages, so a guess at one stage does not help at the next one.
    """
    campaign.verify()
    bench.check_code(campaign)
    if campaign.plan["purpose"] == "benchmark" and (left := unfinished(campaign)):
        raise Refused("the packet must hold every run. " + "; ".join(left))
    shuffle = shuffle or random.SystemRandom().shuffle
    folder, key_path = Path(folder), Path(f"{folder}-key.json")
    if folder.exists() or key_path.exists():
        raise Refused("the packet or its key exists already")
    entries, key = [], {"schema_version": 1, "campaign": campaign.plan["campaign"], "codes": {}}
    for slot in campaign.plan["slots"]:
        record = campaign.record(slot["slot"])
        if not record or record["status"] != "submitted":
            continue
        source = campaign.directory(slot["slot"], record["attempt"]) / "submission"
        for stage, pictures in stage_pictures(campaign.task(slot["task"]), source).items():
            code = secrets.token_hex(6)
            key["codes"][code] = {"slot": slot["slot"], "stage": stage}
            entries.append({"code": code, "task": slot["task"], "stage": stage, "pictures": pictures})
    if not entries:
        raise Refused("there is no submission to rate")
    folder.mkdir(parents=True)
    (folder / "images").mkdir()
    shuffle(entries)
    # All work of one stage is rated before the next stage shows more.
    entries.sort(key=lambda e: STAGES.index(e["stage"]))
    for entry in entries:
        names = []
        for number, picture in enumerate(entry.pop("pictures")):
            name = f"images/{entry['code']}-{number}.png"
            if not cv2.imwrite(str(folder / name), picture[..., ::-1]):
                raise Refused(f"cannot write {name}")
            names.append(name)
        entry["images"] = names
    bench.write_json(key_path, key)
    digest = bench.file_hash(key_path)
    tasks = {name: campaign.task(name) for name in {e["task"] for e in entries}}
    bench.write_atomic(folder / "index.html", page(entries, tasks, digest))
    files = packet_files(folder)
    bench.write_json(folder / PACKET, {"schema_version": 1, "key_sha256": digest, "files": files})
    made = bench.file_hash(folder / PACKET)
    campaign.append("packet", key_sha256=digest, packet_sha256=made, entries=len(entries), files=files)
    return made


def packet_files(folder):
    """Hash of every file of a packet but packet.json."""
    found = {}
    for path in sorted(Path(folder).rglob("*")):
        name = path.relative_to(folder).as_posix()
        if path.is_symlink():
            raise Refused(f"the packet holds a link: {name}")
        if path.is_file() and path.name != ".DS_Store" and name != PACKET:
            found[name] = bench.file_hash(path)
    return found


def check_packet(folder, packet_hash):
    """Refuse a packet whose page, pictures or list of them are not the published ones."""
    listed = Path(folder) / PACKET
    if listed.is_symlink() or not listed.is_file() or bench.file_hash(listed) != packet_hash:
        raise Refused(f"{PACKET} is not the one that was published")
    expected, found = geometry.load_json(listed)["files"], packet_files(folder)
    wrong = sorted(name for name in expected.keys() | found.keys() if expected.get(name) != found.get(name))
    if wrong:
        raise Refused(f"{len(wrong)} files of the packet are missing, changed or new, for example {wrong[0]}")


def sign_ratings(folder, packet_hash, path):
    """Write into the ratings which packet the rater saw, after checking it."""
    ratings = geometry.load_json(path)
    if ratings.get("key_sha256") != geometry.load_json(Path(folder) / PACKET)["key_sha256"]:
        raise Refused("the ratings belong to another packet")
    bench.write_json(path, {**ratings, "packet_sha256": packet_hash})


def page(entries, tasks, key_hash):
    """Rating page. It works offline and saves the ratings as a file."""
    def block(entry):
        task, code = tasks[entry["task"]], entry["code"]
        buttons = "".join(f'<label><input type="radio" name="{code}" value="{n}">{n}</label>' for n in range(1, 6))
        accept = (f'<p>Would you accept this as finished work? '
                  f'<label><input type="radio" name="{code}-accept" value="yes">yes</label>'
                  f'<label><input type="radio" name="{code}-accept" value="no">no</label></p>'
                  if entry["stage"] == "final" else "")
        pictures = "".join(f'<img src="{name}" alt="">' for name in entry["images"])
        points = "".join(f"<li>{html.escape(line)}</li>" for line in task["owner_judges"])
        return (f'<section data-code="{code}" data-stage="{entry["stage"]}"><h2>{html.escape(task["title"])}: '
                f'{entry["stage"]} <small>{code}</small></h2><details><summary>Specification</summary>'
                f'{"".join(f"<p>{html.escape(t)}</p>" for t in task["brief"])}<ul>{points}</ul></details>'
                f'<div>{pictures}</div><p>1 = unusable, 3 = acceptable, 5 = excellent: {buttons}</p>{accept}'
                f'<textarea name="{code}-note" placeholder="Comment"></textarea></section>')
    return f"""<!doctype html><html lang="en"><meta charset="utf-8"><title>Blind rating</title>
<style>body{{font:16px system-ui;max-width:1400px;margin:auto;padding:1rem;background:#eee}}
section{{background:#fff;padding:1rem;margin:1rem 0}}img{{max-width:48%;margin:4px}}label{{margin:0 .6rem}}
textarea{{width:100%}}button{{font-size:1.2rem;padding:.6rem}}</style>
<h1>Blind rating</h1><p>Rate every entry from top to bottom. The order is random and the codes say nothing.
Press the button at the end to save <code>ratings.json</code>.</p>
{"".join(map(block, entries))}
<button>Save ratings.json</button><p id="left"></p>
<script>
document.querySelector('button').onclick = () => {{
  const ratings = {{}}; let open = 0;
  const value = name => document.querySelector(`input[name="${{name}}"]:checked`)?.value;
  for (const s of document.querySelectorAll('section')) {{
    const code = s.dataset.code, rating = value(code), accept = value(code + '-accept');
    if (!rating || (s.dataset.stage === 'final' && !accept)) {{ open++; continue; }}
    ratings[code] = {{rating: +rating, note: s.querySelector('textarea').value}};
    if (accept) ratings[code].accept = accept === 'yes';
  }}
  document.querySelector('#left').textContent = open ? open + ' entries are not rated yet.' : '';
  if (open) return;
  const text = JSON.stringify({{schema_version: 1, key_sha256: '{key_hash}', ratings}}, null, 2);
  const a = document.createElement('a');
  a.href = URL.createObjectURL(new Blob([text], {{type: 'application/json'}}));
  a.download = 'ratings.json'; a.click();
}};
</script></html>
"""


def open_ratings(campaign, ratings, key_path, folder, low, high):
    """Ratings by slot and stage. Refuses a changed key or packet, and missing or unknown entries.

    The rater says which packet was rated, the ledger says which one was made, and the folder
    that came back must still be that one. A submission that the packet left out would look like
    a failed run, so it is refused too.
    """
    if ratings.get("key_sha256") != bench.file_hash(key_path):
        raise Refused("the key is not the one that the packet was made with")
    line = packet_line(campaign, ratings["key_sha256"])
    if line is None:
        raise Refused("the ledger knows no packet with this key")
    made = campaign.events[line]
    if ratings.get("packet_sha256") != made["packet_sha256"]:
        raise Refused("the rater did not confirm this packet. Run `check` with --ratings")
    check_packet(folder, made["packet_sha256"])
    if packet_files(folder) != made["files"]:
        raise Refused("the files of the packet are not the ones in the ledger")
    key = geometry.load_json(key_path)
    if key["campaign"] != campaign.plan["campaign"] or set(ratings["ratings"]) != set(key["codes"]):
        raise Refused("the ratings do not cover exactly the entries of the packet")
    submitted = [slot["slot"] for slot in campaign.plan["slots"]
                 if (campaign.record(slot["slot"]) or {}).get("status") == "submitted"]
    if sorted((e["slot"], e["stage"]) for e in key["codes"].values()) != sorted(
            (slot, stage) for slot in submitted for stage in STAGES):
        raise Refused("the packet does not hold every stage of every submission exactly once")
    opened = {}
    for code, entry in key["codes"].items():
        rating = ratings["ratings"][code]
        if type(rating["rating"]) is not int or not low <= rating["rating"] <= high:
            raise Refused(f"{code}: a rating is a whole number from {low} to {high}")
        if entry["stage"] == "final" and type(rating.get("accept")) is not bool:
            raise Refused(f"{code}: the final picture needs yes or no")
        opened.setdefault(entry["slot"], {})[entry["stage"]] = rating
    return opened


# --- Judgement -----------------------------------------------------------------------

METRICS = ("time", "fresh_tokens", "processed_tokens", "revisions")


def reached(record, rating):
    """Values of a run that reached the target. Any other run counts as infinitely bad."""
    if not (record and record["status"] == "submitted" and rating and rating["final"]["accept"]):
        return dict.fromkeys(METRICS, math.inf)
    metrics = record["metrics"]
    found = {"time": metrics["time_to_submission"], "fresh_tokens": metrics["tokens"]["fresh"],
             "processed_tokens": metrics["tokens"]["processed"], "revisions": metrics["revisions"]}
    missing = [name for name, value in found.items() if value["status"] != "measured"]
    if missing:
        raise Refused(f"{record['slot']}: {', '.join(missing)} not measured")
    return {name: value["value"] for name, value in found.items()}


def beats(name, ours, theirs, rules):
    """Whether our values beat theirs: a clear lead of the median, and most of the pairs.

    Equal values and failures on both sides never count for symplect3d.
    """
    a, b = statistics.median(ours), statistics.median(theirs)
    if math.isinf(a):
        lead = False
    elif name == "revisions":
        lead = b - a >= rules["min_fewer_revisions"]
    else:
        ratio = rules["max_time_ratio"] if name == "time" else rules["max_token_ratio"]
        lead = a <= ratio * b
    won = sum(x < y for x in ours for y in theirs)
    return {"symplect3d": ours, "baseline": theirs, "pairs_won": won, "pairs": len(ours) * len(theirs),
            "beats": lead and won * 9 >= rules["min_pairs_won"] * len(ours) * len(theirs)}


def judge_tasks(campaign, opened, strict):
    """Result per task, and every single rating by arm and stage.

    With `strict`, every repeated run counts against symplect3d: one of its own as failed, one of
    the baseline as the best possible, because the attempt that was dropped may have been that
    good. A baseline run that never got a result counts so in any case.
    """
    rules, results = campaign.rules, {}
    single = {arm: {stage: [] for stage in STAGES} for arm in (OURS, BASELINE)}
    for name in dict.fromkeys(slot["task"] for slot in campaign.plan["slots"]):
        values, ratings = {OURS: [], BASELINE: []}, {OURS: [], BASELINE: []}
        for slot in campaign.plan["slots"]:
            if slot["task"] != name:
                continue
            repeated = strict and len(campaign.attempts(slot["slot"])) > 1
            if slot["arm"] == BASELINE and (repeated or campaign.state(slot["slot"]) == "exhausted"):
                values[BASELINE].append(dict.fromkeys(METRICS, 0))
                ratings[BASELINE].append(dict.fromkeys(STAGES, rules["rating"]["max"]))
                continue
            rating = None if repeated else opened.get(slot["slot"])
            values[slot["arm"]].append(reached(campaign.record(slot["slot"]), rating))
            ratings[slot["arm"]].append({stage: rating[stage]["rating"] if rating else
                                         rules["rating"]["missing"] for stage in STAGES})
        metrics = {m: beats(m, [v[m] for v in values[OURS]], [v[m] for v in values[BASELINE]], rules)
                   for m in METRICS}
        medians = {arm: {stage: statistics.median(r[stage] for r in rows) for stage in STAGES}
                   for arm, rows in ratings.items()}
        for arm, rows in ratings.items():
            for stage in STAGES:
                single[arm][stage] += [row[stage] for row in rows]
        not_lower = medians[OURS]["final"] >= medians[BASELINE]["final"]
        results[name] = {"metrics": metrics, "ratings": medians, "final_rating_not_lower": not_lower,
                         "won": not_lower and all(m["beats"] for m in metrics.values())}
    return results, single


def overall(tasks, single, hidden):
    """More than half of the tasks, at least one of them hidden, and no stage rated lower.

    The mean of a stage is over every rating of every run, not over the medians of the tasks.
    """
    won = [name for name, result in tasks.items() if result["won"]]
    means = {arm: {stage: statistics.fmean(values) for stage, values in stages.items()}
             for arm, stages in single.items()}
    lower = [stage for stage in STAGES if means[OURS][stage] < means[BASELINE][stage]]
    return {"tasks_won": won, "tasks": len(tasks), "hidden_tasks_won": [n for n in won if n in hidden],
            "mean_ratings": means, "stages_rated_lower": lower,
            "win": 2 * len(won) > len(tasks) and any(n in hidden for n in won) and not lower}


def unfinished(campaign):
    """Runs without a result. An open slot is not a failure of an arm."""
    states = {slot["slot"]: campaign.state(slot["slot"]) for slot in campaign.plan["slots"]}
    return [f"{slot}: {state}, so it has no result" for slot, state in states.items()
            if state in ("open", "retry")]


def packet_line(campaign, key_hash):
    """Place in the ledger of the packet with that key, or None."""
    return next((n for n, e in enumerate(campaign.events)
                 if e["event"] == "packet" and e["key_sha256"] == key_hash), None)


def unpublished(campaign, published, key_hash):
    """What the published heads leave open. Who keeps the files could rewrite the whole ledger,
    and only a head that others have seen shows it."""
    unknown = [head for head in published if head not in campaign.heads]
    if unknown:
        raise Refused(f"the ledger was rewritten. It lacks the published head {unknown[0]}")
    missing, line = [], packet_line(campaign, key_hash)
    if campaign.heads[0] not in published:
        missing.append("the ledger head of the plan was not published")
    if campaign.head not in published:
        missing.append("the last ledger head was not published, so lines may have been added since")
    if line is not None and any(e["event"] in ("started", "finished") for e in campaign.events[line:]):
        missing.append("the ledger has runs after the packet was made")
    return missing


def judge(campaign, ratings, key_path, folder, published):
    campaign.verify()
    bench.check_code(campaign)
    tasks = {slot["task"] for slot in campaign.plan["slots"]}
    problems, hidden = bench.plan_problems(
        {name: campaign.plan["files"][f"tasks/{name}.json"] for name in tasks}, campaign.rules)
    report = {"schema_version": 1, "campaign": campaign.plan["campaign"], "ledger_head": campaign.head,
              "published_heads": published,
              "packets": sum(e["event"] == "packet" for e in campaign.events),
              "ledger_repairs": sum(e["event"] == "repaired" for e in campaign.events),
              "attempts": [{"slot": s["slot"], "attempts": [
                  {"status": a.get("finish", {}).get("status", "running"), "retry_reason": a["retry_reason"]}
                  for a in campaign.attempts(s["slot"])]} for s in campaign.plan["slots"]]}
    problems += unfinished(campaign) + unpublished(campaign, published, ratings.get("key_sha256"))
    if campaign.plan["purpose"] != "benchmark":
        problems = ["practice tasks are never judged"]
    if problems:
        return {**report, "verdict": "not_judged", "reasons": problems}
    scale = campaign.rules["rating"]
    opened = open_ratings(campaign, ratings, key_path, folder, scale["min"], scale["max"])
    passes = {}
    for name, strict in (("as_recorded", False), ("repeats_count_against_symplect3d", True)):
        tasks, single = judge_tasks(campaign, opened, strict)
        passes[name] = {**overall(tasks, single, hidden), "by_task": tasks}
    win = all(result["win"] for result in passes.values())
    return {**report, "verdict": "win" if win else "no_win", **passes}


def finite(value):
    """JSON has no infinity. A run that did not reach the target says so."""
    if isinstance(value, float) and math.isinf(value):
        return "target_not_reached"
    if isinstance(value, dict):
        return {k: finite(v) for k, v in value.items()}
    return [finite(v) for v in value] if isinstance(value, list) else value


# --- Commands ------------------------------------------------------------------------

def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    packet = commands.add_parser("packet")
    packet.add_argument("campaign", type=Path)
    packet.add_argument("folder", type=Path, help="new folder for the rater. The key is written beside it")
    checked = commands.add_parser("check")
    checked.add_argument("folder", type=Path)
    checked.add_argument("--packet", required=True, metavar="HASH", help="published hash of packet.json")
    checked.add_argument("--ratings", type=Path, help="finished ratings. The hash is written into them")
    judged = commands.add_parser("judge")
    judged.add_argument("campaign", type=Path)
    judged.add_argument("--ratings", type=Path, required=True)
    judged.add_argument("--key", type=Path, required=True)
    judged.add_argument("--packet", type=Path, required=True, help="folder that the rater used")
    judged.add_argument("--published", nargs="+", required=True, metavar="HEAD",
                        help="every ledger head that was published, from the plan to the last line")
    judged.add_argument("--json", type=Path, required=True)
    commands.add_parser("seal").add_argument("task", type=Path)
    commands.add_parser("verify").add_argument("tasks", type=Path, nargs="+")
    args = parser.parse_args(argv)
    try:
        if args.command == "packet":
            with bench.Campaign.locked(args.campaign) as campaign:
                print(f"packet sha256 {make_packet(campaign, args.folder)}")
                print(f"ledger head {campaign.head}")
            print("Publish both before the rating starts. The rater runs `check` with the packet sha256.")
            print("Give the rater the folder only. Keep the key file apart until the ratings are in.")
        elif args.command == "check":
            check_packet(args.folder, args.packet)
            if args.ratings:
                sign_ratings(args.folder, args.packet, args.ratings)
            print("the packet is the published one" + (", and the ratings name it" if args.ratings else ""))
        elif args.command == "judge":
            report = judge(bench.Campaign(args.campaign), geometry.load_json(args.ratings), args.key,
                           args.packet, args.published)
            bench.write_json(args.json, finite(report))
            print(report["verdict"], *report.get("reasons", []), sep="\n")
            return 1 if report["verdict"] == "not_judged" else 0
        elif args.command == "seal":
            print(json.dumps(seal(args.task)))
        else:
            known = bench.sealed_tasks()
            states = {path: commitment(path.read_bytes()) in known for path in args.tasks}
            for path, ok in states.items():
                print(f"{path.name}: {'matches a commitment' if ok else 'NO COMMITMENT'}")
            return 0 if all(states.values()) else 1
    except (Refused, bench.LedgerError, geometry.EvidenceError, OSError) as error:
        print(f"model_judge: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
