"""Runs the actions of actions.py. It knows nothing about the network, so tests
can call it directly. Nothing in here has to change for a new action."""
import copy
import inspect
import math
import re

from app.actions import ACTIONS, NAME
from app.options import PAGES
from app.replies import refuse


def shown():
    """What the page needs to build its forms."""
    first = PAGES[0] if PAGES else ""
    actions = [{"title": t, "fields": a.get("fields", []), "page": a.get("page", first), "opens": bool(a.get("opens")), "role": a.get("role", "")} for t, a in ACTIONS.items()]
    # A page an action names is there, even if options.py does not list it.
    pages = list(dict.fromkeys(p for p in [*PAGES, *(a["page"] for a in actions)] if p))
    return {"name": NAME, "pages": pages, "actions": actions}


def act(title, entered=None, data=None, who=""):
    """Runs one action like the page does. What a refused action changed is dropped.
    `who` is the name of the person who is signed in."""
    data = {} if data is None else data
    if title not in ACTIONS:
        raise KeyError(f'There is no action "{title}". There are: {", ".join(ACTIONS) or "none yet"}')
    entered = entered or {}
    fields = {}
    for field in ACTIONS[title].get("fields", []):
        key, _, kind = field.partition(":")
        fields[key] = str("" if entered.get(key) is None else entered.get(key)).strip()
        if kind == "picture" and fields[key] and not re.fullmatch(r"/pictures/[\w.-]+", fields[key]):
            return refuse(f"{key} has to be a PNG, JPEG, GIF or WebP picture of at most 2 MB.")
        if kind == "number":
            try:
                value = float(fields[key])
            except ValueError:
                value = math.nan
            if not math.isfinite(value):
                return refuse(f"{key} has to be a number.")
            fields[key] = int(value) if value.is_integer() else value
    after = copy.deepcopy(data)
    run = ACTIONS[title]["run"]
    end = run(fields, after, who) if len(inspect.signature(run).parameters) > 2 else run(fields, after)
    if not isinstance(end, dict) or not isinstance(end.get("ok"), bool):
        raise TypeError(f'The action "{title}" has to end with done(...) or refuse(...).')
    if end["ok"]:
        data.clear()
        data.update(after)
    return end
