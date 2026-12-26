class _Server(FastMCP):
    """A server whose errors never repeat the arguments of a call: some are
    personal data, and errors are kept in logs and conversations."""

    async def call_tool(self, name: str, arguments: dict[str, Any]) -> Any:
        try:
            return await super().call_tool(name, arguments)
        except ToolError as e:
            if not isinstance(e.__cause__, ValidationError):
                raise
            found = e.__cause__.errors(include_url=False, include_input=False)
        problems = [f"{'.'.join(map(str, p['loc']))}: {p['msg']}" for p in found]
        raise ToolError(f"{name} refused its arguments: {'; '.join(problems)}")
