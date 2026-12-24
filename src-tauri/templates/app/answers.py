"""Runs the actions of actions.py. It knows nothing about the network, so tests
can call it directly. Nothing in here has to change for a new action."""
import copy
import math

from app.actions import ACTIONS, NAME
from app.replies import refuse


def shown():
    """What the page needs to build its forms."""
    return {"name": NAME, "actions": [{"title": t, "fields": a.get("fields", [])} for t, a in ACTIONS.items()]}


def act(title, entered=None, data=None):
    """Runs one action like the page does. What a refused action changed is dropped."""
    data = {} if data is None else data
    if title not in ACTIONS:
        raise KeyError(f'There is no action "{title}". There are: {", ".join(ACTIONS) or "none yet"}')
    entered = entered or {}
    fields = {}
    for field in ACTIONS[title].get("fields", []):
        key, _, kind = field.partition(":")
        fields[key] = str("" if entered.get(key) is None else entered.get(key)).strip()
        if kind == "number":
            try:
                value = float(fields[key])
            except ValueError:
                value = math.nan
            if not math.isfinite(value):
                return refuse(f"{key} has to be a number.")
            fields[key] = int(value) if value.is_integer() else value
    after = copy.deepcopy(data)
    end = ACTIONS[title]["run"](fields, after)
    if not isinstance(end, dict) or not isinstance(end.get("ok"), bool):
        raise TypeError(f'The action "{title}" has to end with done(...) or refuse(...).')
    if end["ok"]:
        data.clear()
        data.update(after)
    return end
