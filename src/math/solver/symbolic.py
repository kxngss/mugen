# Runs SymPy for `symbolic.rs`. A line of JSON comes in, and one goes out: the answer as a tree that
# holds nothing but what Mugen knows. What comes in is written by Mugen itself from a formula it has
# read, never by whoever wrote the formula.
import json
import os
import sys
import threading

given = json.loads(sys.stdin.readline())
# Mugen ends this when it takes too long. If Mugen is gone by then, it ends by itself.
clock = threading.Timer(given["seconds"], os._exit, [3])
clock.daemon = True
clock.start()

from sympy import *  # noqa: E402,F403

CALLS = {
    sin: "sin", cos: "cos", tan: "tan", cot: "cot", sec: "sec", csc: "csc", asin: "arcsin",
    acos: "arccos", atan: "arctan", sinh: "sinh", cosh: "cosh", tanh: "tanh", log: "ln",
    Abs: "abs",
}
v = [Symbol("v%d" % i, real=True) for i in range(given["letters"])]
# Stands for any whole number.
k = Symbol("k", integer=True)


class Unknown(Exception):
    pass


def tree(e):
    if e.is_Rational:
        if e.q != 1:
            top = ["num", str(abs(e.p))]
            whole = ["div", top, ["num", str(e.q)]]
            return ["neg", whole] if e.p < 0 else whole
        return ["neg", ["num", str(-e.p)]] if e.p < 0 else ["num", str(e.p)]
    if e == pi:
        return ["pi"]
    if e == E:
        return ["e"]
    if e == k:
        return ["k"]
    if e in v:
        return ["var", v.index(e)]
    if e.is_Add:
        return ["add"] + [tree(term) for term in e.as_ordered_terms()]
    if e.is_Mul:
        if e.as_coeff_Mul()[0].is_negative:
            return ["neg", tree(-e)]
        top, low = fraction(e, exact=True)
        if low != 1:
            return ["div", tree(top), tree(low)]
        return ["mul"] + [tree(factor) for factor in e.as_ordered_factors()]
    if isinstance(e, exp):
        return ["pow", ["e"], tree(e.args[0])]
    if e.is_Pow:
        base, times = e.args
        if times.is_Rational and times.is_negative:
            return ["div", ["num", "1"], tree(base ** -times)]
        if times.is_Rational and times.q != 1:
            return ["root", tree(base ** times.p), int(times.q)]
        return ["pow", tree(base), tree(times)]
    if e.func in CALLS and len(e.args) == 1:
        return ["call", CALLS[e.func], tree(e.args[0])]
    raise Unknown(str(e.func))


def spread(found):
    """The numbers in a set, those that come again and again written with k."""
    if isinstance(found, FiniteSet):
        return list(found)
    if isinstance(found, Union):
        return [one for part in found.args for one in spread(part)]
    if isinstance(found, ImageSet) and found.base_sets == (S.Integers,):
        [n] = found.lamda.variables
        return [expand(found.lamda.expr.subs(n, k))]
    raise Unknown("set")


def solved(left, right, x):
    gone = left - right
    if gone.free_symbols == {x}:
        try:
            found = solveset(gone, x, S.Reals)
            if found is S.EmptySet:
                return {"never": True}
            every = [one if one.has(k) else simplify(one) for one in spread(found)]
            return {"values": [tree(one) for one in every], "all": True}
        except (Unknown, NotImplementedError, ValueError, TypeError):
            pass
    found = [one for one in solve(gone, x) if one.is_real is not False]
    return {"values": [tree(simplify(one)) for one in found], "all": False}


def answer():
    parts = [eval(part) for part in given["parts"]]  # noqa: S307
    x = v[given["by"]] if given["by"] is not None else None
    task = given["task"]
    if task == "solve":
        return solved(parts[0], parts[1], x)
    if task == "system":
        lines = [a - b for a, b in zip(parts[::2], parts[1::2])]
        points = solve(lines, v, dict=True)
        whole = [p for p in points if len(p) == len(v) and all(not e.free_symbols for e in p.values())]
        if len(whole) != len(points):
            raise Unknown("open")
        whole = [p for p in whole if all(e.is_real for e in p.values())]
        return {"points": [[tree(simplify(p[own])) for own in v] for p in whole]}
    if task == "factor":
        return {"value": tree(factor(parts[0]))}
    if task == "simplify":
        return {"value": tree(simplify(parts[0]))}
    done = parts[0].doit()
    if done.has(Integral, Sum, Derivative, Limit, zoo, nan, oo):
        raise Unknown("open")
    return {"value": tree(simplify(done))}


try:
    said = answer()
except Exception as why:  # Whatever went wrong in there, there is no answer.
    said = {"error": type(why).__name__ + ": " + str(why)[:200]}
print(json.dumps(said), flush=True)
os._exit(0)
