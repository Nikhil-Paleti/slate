# Fills an empty slate through its API with invented data, for pictures of closing, reopening and the default view.
# Use: python3 seed.py http://127.0.0.1:7879
import datetime, json, sys, time, urllib.request
B = sys.argv[1]
def call(m, p, b=None):
    r = urllib.request.Request(B + p, method=m, data=None if b is None else json.dumps(b).encode(), headers={"content-type": "application/json"})
    try:
        with urllib.request.urlopen(r) as f:
            t = f.read()
            return json.loads(t) if t else None
    except urllib.error.HTTPError as e:
        sys.exit(f"{m} {p} {b}: {e.read().decode()}")
post = lambda p, b: call("POST", p, b)
day = lambda n: (datetime.date.today() + datetime.timedelta(days=n)).isoformat()
now = int(time.time() * 1000)

post("/api/spaces", {"id": "p", "name": "Personal", "key": "PER", "weekly_min": 900})
post("/api/spaces", {"id": "s", "name": "Side projects", "key": "SP"})
for i, (id, name, why, color, icon, state, budget) in enumerate([
    ("home", "Home", "A calm place to come back to", "teal", "home", "active", 180),
    ("garden", "Garden", "Grow something we can eat", "green", "target", "active", 120),
    ("music", "Music", "Play with friends by summer", "purple", "target", "active", None),
    ("boat", "Sailing", "Learn to sail alone", "blue", "compass", "someday", None),
    ("skate", "Skating", "", "orange", "target", "active", None),
    ("old", "Old list", "", "gray", "target", "active", None),
]):
    post("/api/interests", {"id": id, "name": name, "why": why, "color": color, "icon": icon, "state": state, **({"budget": {"p": budget}} if budget else {})})
for id, name, areas, desc in [
    ("hall", "Paint the hallway", ["home"], "Two coats, warm white."),
    ("shed", "Build a tool shed", ["home", "garden"], "A small shed behind the house, for the bikes and the garden tools."),
    ("beds", "Raised beds", ["garden"], ""),
    ("songs", "Ten songs by heart", ["music"], "One a month."),
    ("jam", "Living room concert", ["music", "home"], ""),
    ("photos", "Sort the old photos", ["old"], ""),
    ("bikes", "Service the bikes", ["old"], ""),
    ("boxes", "Boxes in the attic", ["old"], ""),
]:
    post("/api/projects", {"id": id, "space_id": "p", "name": name, "areas": areas, "status": "active", "description": desc})
for id, color in [("errand", "#e8813a"), ("idea", "#8b5cf6")]:
    post("/api/labels", {"id": id, "space_id": "p", "name": id, "color": color})

def task(id, title, **kw):
    if kw.get("status") in ("todo", "in_progress"): kw.setdefault("estimate", 45)
    post("/api/tasks", {"id": id, "space_id": "p", "title": title, **kw})
task("paint", "Buy two tins of warm white", project_id="hall", status="todo", priority=2, due=day(1), labels=["errand"])
task("tape", "Tape the edges", project_id="hall", status="in_progress", priority=3)
task("sand", "Sand the old paint", project_id="hall", status="done")
task("coat", "First coat", project_id="hall", status="backlog")
task("plan", "Draw the shed to scale", project_id="shed", status="in_progress", priority=2, due=day(0))
task("wood", "Order the timber", project_id="shed", status="todo", priority=1, due=day(3), areas=["music"])
task("base", "Lay the base", project_id="shed", status="backlog")
task("roofn", "Roofing choices", project_id="shed", kind="note", description="Felt is cheap, metal lasts.\n\n- Felt: 10 years\n- Metal: 40 years")
task("soil", "Bring in the soil", project_id="beds", status="todo", due=day(6))
task("seeds", "Pick the seeds", project_id="beds", status="done")
task("chords", "Learn the bridge of song four", project_id="songs", status="todo")
task("invite", "Invite six friends", project_id="jam", status="todo", due=day(9))
task("tap", "Fix the dripping tap", areas=["home"], status="todo", priority=2, due=day(-1))
task("gate", "Rehang the garden gate", areas=["home", "garden"], status="in_progress", priority=1, due=day(2), labels=["errand"], description="It drags on the left side. The hinge is bent.")
task("hinge", "Buy a new hinge", parent_id="gate", status="todo")
task("water", "Set up drip watering", areas=["garden"], status="todo", priority=3)
task("frost", "Frost dates", areas=["garden"], kind="note", description="Last frost is usually in the middle of April.")
task("light", "Find a warmer bulb for the hall", areas=["home"], status="backlog", labels=["idea"])
task("tune", "Tune the piano", areas=["music"], status="todo")
task("scan", "Scan the first album", project_id="photos", status="todo")
task("tyre", "Replace the back tyre", project_id="bikes", status="backlog")
task("ramp", "Look for a ramp nearby", areas=["skate"], status="todo")
task("tax", "Renew the car papers", status="todo", priority=2, due=day(4))
task("gift", "A gift for Sam", status="backlog", labels=["idea"])
for x in ["Unscrew the old hinge", "Check the post is straight", "Oil the latch"]: post("/api/tasks/gate/checklist", {"text": x})
for a, b, k in [("wood", "plan", "relates"), ("wood", "gate", "blocks"), ("water", "gate", "relates"), ("tap", "light", "relates"), ("gate", "paint", "relates")]:
    post("/api/links", {"from": a, "to": b, "kind": k})
post("/api/habits", {"id": "h1", "space_id": "p", "name": "Practice scales", "interest_id": "music", "schedule": {"every": "day"}})
post("/api/habits", {"id": "h2", "space_id": "p", "name": "Water the pots", "interest_id": "garden", "schedule": {"per_week": 3}})
for id, hours in [("plan", [2, 1]), ("tap", [0.5]), ("gate", [1.5]), ("chords", [1]), ("soil", [0.75])]:
    for n, h in enumerate(hours):
        end = now - (n + 1) * 20 * 3600000
        post(f"/api/tasks/{id}/time", {"started_at": end - int(h * 3600000), "ended_at": end})
# Notes on topics: the shed is in Home and Garden, so its notes show in both.
task("sizes", "Shed sizes that need no permit", project_id="shed", kind="note", description="Up to 10 square meters, 2.5 meters high.")
task("oldplan", "First sketch of the shed", project_id="shed", kind="note", status="done")
task("colors", "Color cards from the shop", project_id="hall", kind="note")
task("mix", "What to mix into the soil", project_id="beds", kind="note")
task("wifi", "Where the spare keys are", areas=["home"], kind="note")
# Closed already: a topic of Home with an open task, and an area with a topic in it.
post("/api/projects", {"id": "fence", "space_id": "p", "name": "Mend the fence", "areas": ["home"], "status": "active", "description": "The side by the lane."})
task("posts", "Replace two posts", project_id="fence", status="todo")
task("stain", "Stain it dark", project_id="fence", status="done")
task("fencen", "Which stain we used", project_id="fence", kind="note")
post("/api/projects", {"id": "tricks", "space_id": "p", "name": "First tricks", "areas": ["skate"], "status": "active"})
task("ollie", "Learn an ollie", project_id="tricks", status="todo")
call("DELETE", "/api/interests/old")
call("PATCH", "/api/projects/fence", {"closed": True})
call("PATCH", "/api/interests/skate", {"state": "archived"})
post("/api/tasks", {"id": "blog", "space_id": "s", "title": "Write the first post", "status": "todo", "estimate": 60, "due": day(0)})
print("ready")
# More of everything: enough to scroll, a planned day, finished work this week and archived work.
for n, t in enumerate(["Wash the windows", "Book the boiler check", "Return the drill", "Sharpen the mower", "Clear the gutter", "Label the fuse box", "Swap the winter tyres", "Air the spare room", "Frame the map", "Fix the desk lamp", "Sort the screws", "Oil the front door"]):
    task(f"more{n}", t, areas=[["home", "garden", "music"][n % 3]], status=["todo", "backlog"][n % 2], priority=n % 4)
for id, do_at in [("tap", "09:30"), ("paint", "13:00"), ("tune", None)]: call("PATCH", f"/api/tasks/{id}", {"do_on": day(0), **({"do_at": do_at} if do_at else {})})
for id, n in [("soil", 1), ("water", 2)]: call("PATCH", f"/api/tasks/{id}", {"do_on": day(n)})
for id, t, p in [("ar1", "Pick a paint color", "hall"), ("ar2", "Measure the shed corner", "shed")]:
    task(id, t, project_id=p, status="done"); call("PATCH", f"/api/tasks/{id}", {"archived_at": now})
post("/api/tasks/gate/checklist", {"text": "Paint over the scratches"})
