"""Personal data given to the tools of the generated Register server is in no
error, no printed object and no log (scripts/check-mcp.sh). Speaks the
protocol to the server through the SDK's client. Needs the `mcp` package."""

import asyncio
import io
import json
import logging

from mcp.shared.memory import create_connected_server_and_client_session
from register_mcp.models import Member
from register_mcp.server import create_server

ADA = {"name": "Ada Surname", "email": "ada@example.org", "level": 3}


async def main() -> None:
    log = io.StringIO()
    handler = logging.StreamHandler(log)
    logging.getLogger().addHandler(handler)
    logging.getLogger().setLevel(logging.INFO)
    server = create_server()
    async with create_connected_server_and_client_session(server._mcp_server) as client:

        async def call(tool, arguments):
            r = await client.call_tool(tool, arguments)
            return r.isError, json.dumps([c.text for c in r.content])

        assert await call("join", {"member": ADA}) == (False, '["1"]')
        found = await call("find_member", {"wanted": ADA["email"], "most": 1})
        assert found == (False, '["Ada Surname"]'), found
        # Each refusal says which argument and why, and never repeats one.
        for tool, arguments, named in [
            ("find_member", {"wanted": "ada at example", "most": 1}, "wanted"),
            ("find_member", {"wanted": "ada@example.org" * 30, "most": 1}, "wanted"),
            # A problem of another argument says nothing of this one either.
            ("find_member", {"wanted": "ada@example.org", "most": 99}, "most"),
            ("find_member", {"wanted": ["ada@example.org"], "most": 1}, "wanted"),
            ("join", {"member": {**ADA, "level": 9}}, "member.level"),
            ("join", {"member": {**ADA, "email": "ada surname"}}, "member.email"),
            ("join", {"member": {"name": "Ada Surname", "level": 1}}, "member.email"),
            ("join", {"member": "Ada Surname"}, "member"),
            # Nobody has it: the library's refusal.
            ("find_member", {"wanted": "eve@example.org", "most": 1}, "refused"),
        ]:
            failed, text = await call(tool, arguments)
            assert failed and named in text, (tool, arguments, text)
            for part in ("ada@", "ada ", "Ada", "Surname", "eve@"):
                assert part not in text, (part, text)
            print("refused:", text)
        tools = {t.name: t for t in (await client.list_tools()).tools}
    wanted = tools["find_member"].inputSchema["properties"]["wanted"]
    assert "personal data" in wanted["description"], wanted
    assert wanted["maxLength"] == 254 and "pattern" in wanted, wanted
    printed = repr(Member(**ADA))
    assert "Ada" not in printed and "ada@" not in printed and "level=3" in printed, printed
    try:
        Member(**{**ADA, "email": "ada surname"})
    except ValueError as e:
        assert "surname" not in str(e), e
    else:
        raise AssertionError("accepted")
    assert "Ada" not in log.getvalue() and "ada@" not in log.getvalue(), log.getvalue()
    print("personal data stays out of errors, objects and logs")


asyncio.run(main())
