"""Call the library's function for `tool` within its contract.

Arguments outside the contract are refused before the call (ValueError,
an input error the client can act on); `keywords` (the context) are
given to the library as they are. None from the library is the result
when it is optional ("not found"); otherwise it is a refusal, an input
error when the operation may refuse. A result outside the contract is an
error of the library (ContractBrokenError).
"""
names = [p.name for p in tool.parameters]
unknown = sorted(set(arguments) - set(names))
if unknown:
    raise ValueError(f"{tool.name} takes no {', '.join(unknown)}")
missing = [n for n in names if n not in arguments]
if missing:
    raise ValueError(f"{tool.name} needs {', '.join(missing)}")
for p in tool.parameters:
    check(p, arguments[p.name], p.name)
given = {p.keyword: arguments[p.name] for p in tool.parameters}
result = getattr(library, tool.function)(**given, **(keywords or {}))
if result is None:
    if tool.result.optional:
        return None
    if tool.refuses:
        raise ValueError(f"{tool.name} refused these arguments")
    raise ContractBrokenError(f"{tool.function} gave no result")
try:
    check(tool.result, result, "the result")
except ValueError as e:
    raise ContractBrokenError(f"{tool.function} broke its contract: {e}") from None
return result
