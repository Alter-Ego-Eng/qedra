def server_of(tool_set: str) -> FastMCP:
    """The server of a tool set of the profile (`routing.SETS`)."""
    return create_server(tools_of(tool_set))


def main() -> None:
    """Serve on standard input and output the tool set the first argument
    names, every tool when none is named."""
    sets = sys.argv[1:]
    (server_of(sets[0]) if sets else create_server()).run()
