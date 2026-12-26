from __future__ import annotations

import ast
import csv
import re
from dataclasses import dataclass
from fractions import Fraction
from pathlib import Path
from string import ascii_lowercase

PI = "3.141592653589793"


@dataclass(frozen=True)
class Field:
    name: str
    number: str
    unit: str

    @classmethod
    def parse(cls, text: str) -> Field:
        name, _, value = text.partition(":")
        number, _, unit = value.partition(":")
        return cls(f"v_{name}", number, unit)


def calculate(node: ast.AST, numbers: dict[str, Fraction]) -> Fraction:
    match node:
        case ast.Name(id=name):
            return numbers[name]
        case ast.Constant(value=int() | float() as number):
            return Fraction(str(number))
        case ast.BinOp(left, op, right):
            a, b = calculate(left, numbers), calculate(right, numbers)
            match op:
                case ast.Add():
                    return a + b
                case ast.Sub():
                    return a - b
                case ast.Mult():
                    return a * b
                case ast.Div():
                    return a / b
    raise ValueError(ast.dump(node))


@dataclass(frozen=True)
class Topic:
    name: str
    inputs: str
    expression: str
    unit: str
    balance: str
    profile: str

    @property
    def fields(self) -> tuple[Field, ...]:
        return tuple(Field.parse(s) for s in self.inputs.split())

    @property
    def key(self) -> str:
        return self.name.lower().replace(" ", "_").replace("-", "_")

    def numbers(self, factor: Fraction) -> dict[str, Fraction]:
        result = {k: Fraction(v.number) for k, v in zip(ascii_lowercase, self.fields)}
        result["a"] *= factor
        result["p"] = Fraction(PI)
        return result

    def expected(self, factor: Fraction) -> Fraction:
        return self.solve(self.numbers(factor))

    def solve(self, numbers: dict[str, Fraction]) -> Fraction:
        left, right = self.balance.split("=")
        tree = ast.parse(f"({left})-({right})", mode="eval").body
        at_zero = calculate(tree, numbers | {"y": Fraction(0)})
        at_one = calculate(tree, numbers | {"y": Fraction(1)})
        return -at_zero / (at_one - at_zero)

    @property
    def limit(self) -> Fraction:
        return self.expected(Fraction(1)) * Fraction(10001, 10000)

    def write(self, folder: Path) -> tuple[Path, Path]:
        part = folder / f"{self.key}.arcl"
        rule = part.with_suffix(".arql")
        names = {k: v.name for k, v in zip(ascii_lowercase, self.fields)}
        names["p"] = PI
        expression = re.sub("[a-z]", lambda m: names[m[0]], self.expression)
        lines = ["arc 0.1.0", "", f"part {self.key} {{"]
        lines.extend(
            f"  in {f.name} = {f.number} {f.unit}".rstrip() for f in self.fields
        )
        lines.append(f"  response = {expression}")
        dims = [names[k] for k in self.profile if k != "-"]
        if len(dims) in (1, 2):
            length = dims[1] if len(dims) == 2 else "40 mm"
            lines.append(f"  stock = cylinder {{ d = {dims[0]}, length = {length} }}")
        if len(dims) == 3:
            lines.append(
                f"  stock = block {{ length = {dims[0]}, width = {dims[1]}, height = {dims[2]} }}"
            )
        part.write_text("\n".join([*lines, "}", ""]))
        limit = f"{float(self.limit):.15f}".rstrip("0").rstrip(".")
        rule.write_text(f'''arc 0.1.0

rule study_limit {{
  for item in {self.key}
  check item.response <= {limit} {self.unit}
  say "{self.name} exceeds the study threshold"
}}
''')
        return part, rule


def topics() -> tuple[Topic, ...]:
    with Path(__file__).with_name("topics.csv").open(newline="") as source:
        rows = csv.reader(source, delimiter="|")
        next(rows)
        return tuple(Topic(*row) for row in rows)
