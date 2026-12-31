"""Reads the steps of a script without running it, and prepares it for running.

What a script writes as `with step(...):` becomes something that can be repeated, and the parts of `with together():` become
functions that can run beside each other. The two use the same numbers for the steps (`line:column`), so what happens while it
runs can be shown on the picture drawn before.
"""

from __future__ import annotations

import ast

GROUPS = {"together", "first", "background", "later"}
TURNS = {"ai", "you"}
SCOPES = (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef, ast.Lambda)
COMPREHENSIONS = (ast.ListComp, ast.SetComp, ast.DictComp, ast.GeneratorExp)


def key(node: ast.AST) -> str:
    return f"{node.lineno}:{node.col_offset}"


def called(node: ast.AST | None) -> str:
    """The name of what is called: `step`, `ai.turn`, also when it is written `perecix.step`."""
    if not isinstance(node, ast.Call):
        return ""
    names, f = [], node.func
    while isinstance(f, ast.Attribute):
        names.append(f.attr)
        f = f.value
    if not isinstance(f, ast.Name):
        return ""
    names = [*names, f.id][::-1]
    return ".".join(names[1:] if names[0] == "perecix" and len(names) > 1 else names)


def text(node: ast.AST | None, source: str) -> str:
    if isinstance(node, ast.Constant) and isinstance(node.value, str):
        return node.value
    if isinstance(node, ast.JoinedStr):
        return "".join(str(v.value) if isinstance(v, ast.Constant) else "…" for v in node.values)
    return (ast.get_source_segment(source, node) or "") if node is not None else ""


def number(call: ast.Call, name: str) -> float | None:
    for k in call.keywords:
        if k.arg == name and isinstance(k.value, ast.Constant) and isinstance(k.value.value, (int, float)):
            return k.value.value
    return None


def head(stmt: ast.stmt) -> ast.Call | None:
    """The call of a `with` that belongs to us."""
    if isinstance(stmt, ast.With) and len(stmt.items) == 1:
        call = stmt.items[0].context_expr
        if called(call) == "step" or called(call) in GROUPS:
            return call
    return None


def secret(nodes: list[ast.stmt], functions: dict[str, ast.AST], seen: frozenset = frozenset()) -> bool:
    """Whether it touches the Safe, also in the script's own functions. If in doubt, it does."""
    for n in (x for s in nodes for x in ast.walk(s)):
        if isinstance(n, (ast.Name, ast.Attribute)) and "safe" in (getattr(n, "id", ""), getattr(n, "attr", "")):
            return True
        if isinstance(n, ast.keyword) and n.arg == "secret":
            return True
        if isinstance(n, ast.Name) and n.id in functions and n.id not in seen and secret([functions[n.id]], functions, seen | {n.id}):
            return True
    return False


def describe(source: str) -> list[dict]:
    """The steps in the order they are written, as a tree. Raises SyntaxError."""
    tree = ast.parse(source)
    functions = {n.name: n for n in ast.walk(tree) if isinstance(n, (ast.FunctionDef, ast.AsyncFunctionDef))}

    def turns(stmt: ast.AST) -> list[dict]:
        out = []
        for n in ast.walk(stmt):
            name = called(n)
            if name.split(".")[0] in TURNS and name.endswith(".turn") and n.args:
                out.append({"id": key(n), "kind": name.split(".")[0], "name": text(n.args[0], source), "line": n.lineno})
        return sorted(out, key=lambda o: [int(v) for v in o["id"].split(":")])

    def block(stmts: list[ast.stmt], inside: frozenset) -> list[dict]:
        out: list[dict] = []
        for s in stmts:
            call = head(s)
            if call is not None:
                name, body = called(call), block(s.body, inside)
                item = {"id": key(s), "kind": name, "line": s.lineno, "children": body}
                if name == "step":
                    item |= {"name": text(call.args[0] if call.args else None, source), "secret": secret(s.body, functions), "timeout": number(call, "timeout"), "retry": number(call, "retry") or 0}
                    item["scripts"] = [text(n.args[0], source) for n in ast.walk(s) if called(n) == "script.run" and n.args]
                if name == "step" or body:
                    out.append(item)
            elif isinstance(s, ast.If):
                yes, no = block(s.body, inside), block(s.orelse, inside)
                if yes or no:
                    out.append({"id": key(s), "kind": "if", "name": text(s.test, source), "line": s.lineno, "children": yes, "otherwise": no})
            elif isinstance(s, (ast.For, ast.While)):
                body = block(s.body, inside)
                if body:
                    out.append({"id": key(s), "kind": "loop", "name": text(s.iter if isinstance(s, ast.For) else s.test, source), "line": s.lineno, "children": body})
            elif isinstance(s, ast.With):
                out += block(s.body, inside)
            elif isinstance(s, ast.Try):
                out += block(s.body + s.orelse + s.finalbody, inside)
            elif not isinstance(s, SCOPES):
                out += turns(s)
                # A function of the script with steps in it: they are shown where it is called.
                for n in ast.walk(s):
                    f = called(n)
                    if f in functions and f not in inside:
                        out += block(functions[f].body, inside | {f})
        return out

    return block(tree.body, frozenset())


def assigned(stmts: list[ast.stmt]) -> list[str]:
    """The names given a value here, not counting those of inner functions."""
    names: set[str] = set()

    def visit(n: ast.AST) -> None:
        if isinstance(n, SCOPES):
            if not isinstance(n, ast.Lambda):
                names.add(n.name)
            return
        if isinstance(n, COMPREHENSIONS):
            for inner in ast.walk(n):
                if isinstance(inner, ast.NamedExpr):
                    names.add(inner.target.id)
            return
        if isinstance(n, ast.Name) and isinstance(n.ctx, ast.Store):
            names.add(n.id)
        elif isinstance(n, (ast.Import, ast.ImportFrom)):
            names.update((a.asname or a.name).split(".")[0] for a in n.names if a.name != "*")
        elif isinstance(n, ast.ExceptHandler) and n.name:
            names.add(n.name)
        for child in ast.iter_child_nodes(n):
            visit(child)

    for s in stmts:
        visit(s)
    return sorted(names)


def leaves(stmts: list[ast.stmt]) -> bool:
    """A `break` or `continue` that belongs to a loop around these."""
    for s in stmts:
        if isinstance(s, (ast.Break, ast.Continue)):
            return True
        if isinstance(s, SCOPES):
            continue
        parts = [s.orelse] if isinstance(s, (ast.For, ast.While, ast.AsyncFor)) else [getattr(s, f, []) for f in ("body", "orelse", "finalbody")]
        parts += [h.body for h in getattr(s, "handlers", [])] + [c.body for c in getattr(s, "cases", [])]
        if any(leaves(p) for p in parts):
            return True
    return False


class Prepare(ast.NodeTransformer):
    def __init__(self) -> None:
        self.depth, self.count = 0, 0  # how many functions and classes of the script we are in

    def fresh(self) -> str:
        self.count += 1
        return f"__perecix_{self.count}"

    def scope(self, node):
        self.depth += 1
        self.generic_visit(node)
        self.depth -= 1
        return node

    visit_FunctionDef = visit_AsyncFunctionDef = visit_ClassDef = visit_Lambda = scope

    def visit_Call(self, node: ast.Call):
        name = called(node)
        if name.split(".")[0] in TURNS and name.endswith(".turn"):
            node.keywords.append(ast.keyword("_id", ast.Constant(key(node))))
            ast.fix_missing_locations(node)
        self.generic_visit(node)
        return node

    def visit_With(self, node: ast.With):
        call = head(node)
        if call is None:
            self.generic_visit(node)
            return node
        kind, id_ = called(call), key(node)
        if kind != "step":
            return self.group(node, call, kind, id_)
        loose = leaves(node.body)
        self.generic_visit(node)
        call.keywords += [ast.keyword("_id", ast.Constant(id_)), ast.keyword("_once", ast.Constant(loose))]
        if loose:  # it can't be repeated, a loop of ours would catch its `break`
            return ast.fix_missing_locations(node)
        name = self.fresh()
        node.items[0].context_expr = ast.Name(name, ast.Load())
        loop = ast.For(ast.Name(name, ast.Store()), ast.Call(ast.Name("__perecix_tries", ast.Load()), [call], []), [node], [])
        return ast.fix_missing_locations(ast.copy_location(loop, node))

    def group(self, node: ast.With, call: ast.Call, kind: str, id_: str):
        parts = [[s] for s in node.body] if kind in ("together", "first") else [node.body]
        out: list[ast.stmt] = []
        names = []
        for part in parts:
            stored = assigned(part)
            body = [r for s in part for r in self.many(self.visit(s))]
            if stored and self.depth:
                # In a function these have to exist there first.
                out += [ast.If(ast.Constant(False), [ast.Assign([ast.Name(n, ast.Store())], ast.Constant(None)) for n in stored], [])]
            share = [(ast.Nonlocal if self.depth else ast.Global)(stored)] if stored else []
            name = self.fresh()
            names.append(name)
            args = ast.arguments(posonlyargs=[], args=[], kwonlyargs=[], kw_defaults=[], defaults=[])
            out.append(ast.FunctionDef(name=name, args=args, body=[*share, *body], decorator_list=[], type_params=[]))
        run = ast.Call(ast.Name("__perecix_group", ast.Load()), [ast.Constant(kind), ast.Constant(id_), ast.List([ast.Name(n, ast.Load()) for n in names], ast.Load())], [])
        target = node.items[0].optional_vars
        out.append(ast.Assign([target], run) if target is not None else ast.Expr(run))
        return [ast.fix_missing_locations(ast.copy_location(s, node)) for s in out]

    @staticmethod
    def many(r) -> list[ast.stmt]:
        return r if isinstance(r, list) else [r]


def prepare(source: str, name: str):
    """The code to run."""
    return compile(Prepare().visit(ast.parse(source, name)), name, "exec", dont_inherit=True)
