import ast
import re
from fractions import Fraction
from pathlib import Path

from topics import Topic, topics


def literal(value: Fraction) -> str:
    return f"({value.numerator} / {value.denominator} : Rat)"


def term(expression: str, values: dict[str, Fraction]) -> str:
    def replace(match: re.Match[str]) -> str:
        text = match[0]
        if text[0].isdigit():
            return literal(Fraction(text)) if "." in text else text
        return literal(values[text]) if text in values else text

    if not re.fullmatch(r"[a-dpy0-9.+*/()-]+", expression):
        raise ValueError(expression)
    return re.sub(r"[0-9]+(?:[.][0-9]+)?|[a-dpy]", replace, expression)


def theorem(case: Topic) -> str:
    letters = " ".join(sorted(set(re.findall("[a-dp]", case.expression))))
    guards = []
    for node in ast.walk(ast.parse(case.expression, mode="eval")):
        if (
            isinstance(node, ast.BinOp)
            and isinstance(node.op, ast.Div)
            and not isinstance(node.right, ast.Constant)
        ):
            den = term(ast.unparse(node.right).replace(" ", ""), {})
            guards.append(f"(nz{len(guards)} : {den} ≠ 0)")
    lhs, rhs = case.balance.split("=")
    return f"theorem law_{case.key} ({letters} y : Rat) {' '.join(guards)} : y = {term(case.expression, {})} ↔ {term(lhs, {})} = {term(rhs, {})} := by grind"


def witness(case: Topic, n: int) -> str:
    factor = Fraction(n, 10)
    value = case.expected(factor)
    expression = term(case.expression, case.numbers(factor))
    limit = literal(Fraction(f"{float(case.limit):.15f}"))
    expected = str(value <= case.limit).lower()
    return f"example : ({expression} : Rat) = {literal(value)} ∧ verdict ({expression}) {limit} = {expected} := by decide +kernel"


if __name__ == "__main__":
    cases = topics()
    if len(cases) != 100 or len({case.key for case in cases}) != 100:
        raise ValueError("expected 100 distinct studies")
    print(Path("assets/proof/lean/Studio/Studies.lean").read_text())
    print("namespace Arc.Studies")
    for case in cases:
        print(theorem(case))
        for n in (9, 10, 11):
            print(witness(case, n))
    print("end Arc.Studies")
