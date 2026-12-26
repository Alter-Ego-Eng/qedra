def annotations(tool: contract.Tool) -> ToolAnnotations:
    """The MCP annotations of a tool, from its effect."""
    return ToolAnnotations(
        title=tool.title,
        readOnlyHint=tool.effect == "read-only",
        destructiveHint=tool.effect == "destructive",
        idempotentHint=tool.effect == "read-only",
        openWorldHint=tool.open_world,
    )
