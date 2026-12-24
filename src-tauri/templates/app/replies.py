"""How an action ends: done with a result, or refused with the reason."""


def done(result="Done."):
    return {"ok": True, "status": 200, "body": {"result": result}}


def refuse(reason):
    return {"ok": False, "status": 409, "body": {"error": str(reason)}}
