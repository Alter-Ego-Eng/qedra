@dataclass(frozen=True)
class Call:
    """The call of the library for one tool call, as the wrapper receives it.

    `call(arguments)` runs the library within the tool's contract and gives
    its result. `context` is what the profile's context factory made for
    this tool call (None without one); the library receives it as the
    keyword `context_keyword`.
    """

    tool: Tool
    library: Any
    context: Any = None
    context_keyword: str | None = None

    def __call__(self, arguments: Mapping[str, Any]) -> Any:
        keywords = {}
        if self.context_keyword is not None:
            keywords[self.context_keyword] = self.context
        return call(self.tool, self.library, arguments, keywords)
