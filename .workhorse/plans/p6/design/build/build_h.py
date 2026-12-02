"""Builds the direction H mockups (h-*.html) for the P6 design loop.

The shell (styles, sidebar, safety-mode band) is in shell.html, lifted from
round 1's principals mockup, which matched the app's chrome, so every
page shares it.
Shared pieces (role chips, the held-back rows, status chips) are one function
each, so they read the same on every page that holds them.

    python3 .workhorse/plans/p6/design/build/build_h.py
"""

import pathlib
import re

ROOT = pathlib.Path(__file__).resolve().parents[5]
MOCKUPS = ROOT / ".workhorse/design/mockups/p6"
BASE = (pathlib.Path(__file__).parent / "shell.html").read_text()

BASE_CSS = re.search(r"<style>(.*?)</style>", BASE, re.S).group(1)
SIDEBAR = re.search(r"(<aside>.*?</aside>)", BASE, re.S).group(1)

EXTRA_CSS = """
.hdr{display:flex;align-items:center;gap:8px;margin-bottom:.35em}
.hdr .grow{flex:1}
.crumb{display:inline-flex;align-items:center;gap:4px;font-size:.875rem;color:rgba(0,0,0,.6)}
.crumb svg{width:18px;height:18px;fill:rgba(0,0,0,.54)}
.title{display:flex;align-items:center;gap:12px}
.title .h4{font-family:monospace;font-size:1.75rem}
tr.sect td{background:rgba(0,0,0,.03);padding-top:4px;padding-bottom:4px;font-size:.75rem;font-weight:500;line-height:1.66;letter-spacing:.08333em;text-transform:uppercase;color:rgba(0,0,0,.6)}
tr.sect td .cap{text-transform:none;letter-spacing:.03333em;font-weight:400;margin-left:8px}
tr.held td{background:rgba(0,0,0,.02)}
.chip.role{font-family:monospace;font-size:.75rem}
.chip.role.x{background:rgba(0,0,0,.04);color:rgba(0,0,0,.38)}
.chip.role.x .nm{text-decoration:line-through;color:inherit}
.matrix th,.matrix td{padding:0 8px;height:32px}
.matrix th{height:40px}
.matrix td.noun{white-space:nowrap}
.matrix th.verb,.matrix td.cell{text-align:center;width:68px}
.matrix td.cell svg{width:20px;height:20px;vertical-align:middle}
.matrix td.cell svg.on{fill:#ed6c02}
.matrix td.cell svg.off{fill:rgba(0,0,0,.38)}
.matrix tr.sect td{height:26px}
.matrix tr.muted td.noun{color:rgba(0,0,0,.6)}
.dialog ul{margin:8px 0 0;padding-left:20px;font-size:.875rem;line-height:1.7}
.dialog .d-text{font-size:1rem;color:rgba(0,0,0,.6);margin:0}
.check{display:flex;align-items:center;gap:4px;margin-top:12px;font-size:.875rem}
.check svg{width:24px;height:24px;fill:rgba(0,0,0,.6)}
.check svg.on{fill:#ed6c02}
.field.dis .box{border-color:rgba(0,0,0,.12)}
.field.dis label{color:rgba(0,0,0,.38)}
.q{font-size:1.25rem;line-height:2.2;color:rgba(0,0,0,.87)}
.q .sel{display:inline-flex;align-items:center;height:36px;padding:0 2px 0 10px;margin:0 2px;border:1px solid rgba(0,0,0,.23);border-radius:4px;background:#fff;vertical-align:middle;line-height:1}
.q .sel svg{width:24px;height:24px;fill:rgba(0,0,0,.54)}
.pg.sub{padding-left:32px}
.dialog .actions .grow{flex:1}
.dialog .rolerow{display:flex;align-items:flex-start;gap:8px;margin-top:16px}
"""

ICON = {
    "lock": "M18 8h-1V6c0-2.76-2.24-5-5-5S7 3.24 7 6v2H6c-1.1 0-2 .9-2 2v10c0 1.1.9 2 2 2h12c1.1 0 2-.9 2-2V10c0-1.1-.9-2-2-2zm-6 9c-1.1 0-2-.9-2-2s.9-2 2-2 2 .9 2 2-.9 2-2 2zm3.1-9H8.9V6c0-1.71 1.39-3.1 3.1-3.1 1.71 0 3.1 1.39 3.1 3.1v2z",
    "caret": "M7 10l5 5 5-5z",
    "more": "M16.59 8.59 12 13.17 7.41 8.59 6 10l6 6 6-6z",
    "back": "M20 11H7.83l5.59-5.59L12 4l-8 8 8 8 1.41-1.41L7.83 13H20v-2z",
    "copy": "M16 1H4c-1.1 0-2 .9-2 2v14h2V3h12V1zm3 4H8c-1.1 0-2 .9-2 2v14c0 1.1.9 2 2 2h11c1.1 0 2-.9 2-2V7c0-1.1-.9-2-2-2zm0 16H8V7h11v14z",
    "del": "M6 19c0 1.1.9 2 2 2h8c1.1 0 2-.9 2-2V7H6v12zM19 4h-3.5l-1-1h-5l-1 1H5v2h14V4z",
    "cbon": "M19 3H5c-1.11 0-2 .9-2 2v14c0 1.1.89 2 2 2h14c1.11 0 2-.9 2-2V5c0-1.1-.89-2-2-2zm-9 14l-5-5 1.41-1.41L10 14.17l7.59-7.59L19 8l-9 9z",
    "x": "M19 6.41 17.59 5 12 10.59 6.41 5 5 6.41 10.59 12 5 17.59 6.41 19 12 13.41 17.59 19 19 17.59 13.41 12z",
    "cboff": "M19 5v14H5V5h14m0-2H5c-1.1 0-2 .9-2 2v14c0 1.1.9 2 2 2h14c1.1 0 2-.9 2-2V5c0-1.1-.9-2-2-2z",
}


def svg(name, cls=""):
    c = f' class="{cls}"' if cls else ""
    return f'<svg{c} viewBox="0 0 24 24" aria-hidden="true"><path d="{ICON[name]}"/></svg>'


def sidebar(selected):
    """The shell's sidebar with Principals, its Tailnet and Machine grants sub-entries, and Roles
    under Access, with `selected` marked."""
    s = SIDEBAR.replace('<a class="pg sel" href="#" aria-current="page">Principals</a>',
                        '<a class="pg" href="#">Principals</a><a class="pg sub" href="#">Tailnet grants</a>'
                        '<a class="pg sub" href="#">Machine grants</a>'
                        '<a class="pg" href="#">Roles</a>')
    return re.sub(rf'<a class="(pg(?: sub)?)" href="#">{selected}</a>',
                  rf'<a class="\1 sel" href="#" aria-current="page">{selected}</a>', s, count=1)


def page(name, title, selected, body, overlay=""):
    html = (
        "<!-- spec: platform/auth-control-plane.md -->\n<!doctype html>\n"
        '<html lang="en-AU"><head><meta charset="utf-8">'
        '<meta name="viewport" content="width=device-width,initial-scale=1">'
        f"<title>{title}</title><style>{BASE_CSS}{EXTRA_CSS}</style></head>"
        f'<body><div class="app">{sidebar(selected)}<main><div class="container stack">\n'
        f"{body}\n</div></main></div>{overlay}</body></html>\n"
    )
    assert "—" not in html, f"em-dash in {name}"
    (MOCKUPS / name).write_text(html)


# ---- shared pieces -------------------------------------------------------


def role(name, struck=False, locked=False, via="a tailnet grant"):
    cls = "chip role" + (" x" if struck else "")
    # A lock marks a role held through a tailnet grant: it is changed on the grant, not here.
    icon = svg("lock") if locked else ""
    title = f' title="Held through {via}"' if locked else ""
    return f'<span class="{cls}"{title}>{icon}<span class="nm">{name}</span></span>'


def roles(*chips):
    return '<div class="chips">' + "".join(chips) + "</div>"


def status(text, tone=""):
    return f'<span class="chip {tone}">{text}</span>' if text else ""


def cap(text):
    return f'<span class="cap cell-cap">{text}</span>' if text else ""


def suspended_by(actor, date, reason):
    """The Suspended state with who suspended, when and why. Reads the same everywhere."""
    return status("suspended") + cap(f"by {actor}, {date}") + cap(reason)


TOMAS_SUSPENDED = suspended_by("mei.tanaka", "3 Nov 2026", "Laptop reported stolen")


def suspended_beside(actor, date, reason=""):
    """The Suspended state beside a name, for tables with no Status column."""
    return (status("suspended").replace('class="chip "', 'class="chip" style="margin-left:8px"')
            + cap(f"by {actor}, {date}") + cap(reason))

def through(*pairs):
    """One line per role that is not plainly held directly: the tailnet grant that
    gives it, or the date a direct holding ends. Pairs are (role, grant) or
    (role, "until <date>")."""
    return "".join(cap(f"{r} {how}" if how.startswith("until") else f"{r} through tailnet grant {how}")
                   for r, how in pairs)


def grant_held(grant):
    """The Held cell for a role given by a tailnet grant."""
    return f"Through tailnet grant {grant}"


def name_cell(name, sub="", href=True):
    n = f'<a class="mono" href="#">{name}</a>' if href else f'<span class="mono">{name}</span>'
    return n + cap(sub)


def field(label, value, width=None, ph=False, caret=False, mono=False, fw=False):
    style = f' style="width:{width}px"' if width else ""
    cls = "field fw" if fw else "field"
    box = "box" + (" ph" if ph else "") + (" mono" if mono else "")
    c = svg("caret", "car") if caret else ""
    return f'<div class="{cls}"{style}><label>{label}</label><div class="{box}">{value}{c}</div></div>'


FLEET_TOTAL = 412
FLEET_GROUPS = 14
# People holding only `everyone`, held back like the fleet. Nine people are listed,
# so the tailnet has 37 person principals in all.
PEOPLE_HELD = 28
PEOPLE_LISTED = 9
PEOPLE_TOTAL = PEOPLE_HELD + PEOPLE_LISTED


def show(n):
    return f'<span class="btn o s">Show {n}</span>'


def held_row(first, cells, n):
    """A count of principals held back as one row, with Show under the count.
    Reads the same on every page that holds them back; the last cell is
    right-aligned like the column it sits in."""
    mid = "".join(f"<td>{c}</td>" for c in cells[:-1])
    return (f'<tr class="held"><td>{first}<div style="margin-top:4px">{show(n)}</div></td>'
            f'{mid}<td class="r">{cells[-1]}</td></tr>')


def fleet_count(n, where):
    return f'<a href="#">{n} fleet machines</a>' + cap(f"in {where}")


def people_count(n):
    return f'<a href="#">{n} people</a>' + cap("holding only everyone")


def fleet_rows(cols, outliers, extra_cells, surfaced=0):
    """The fleet held back on the principals list: a section row, the outliers
    holding a role beyond fleet-machine, then the remainder as one held row. A fleet
    machine needing attention sorts with the other warnings instead (surfaced)."""
    out = [f'<tr class="sect"><td colspan="{cols}">Fleet machines</td></tr>']
    out += outliers
    rest = FLEET_TOTAL - len(outliers) - surfaced
    out.append(held_row(fleet_count(rest, f"{FLEET_GROUPS} groups"), extra_cells, rest))
    return "".join(out)


def header(title, *buttons):
    return f'<div class="hdr"><h2 class="h6">{title}</h2><span class="grow"></span>{"".join(buttons)}</div>'


QP = '<span class="btn o">Query permissions</span>'


# ---- h-principals --------------------------------------------------------


def row(cells, cls=""):
    c = f' class="{cls}"' if cls else ""
    return f"<tr{c}>" + "".join(f"<td>{x}</td>" for x in cells) + "</tr>"


def person(name, chips, last, st="", cls=""):
    return row([name_cell(f"{name}@example.org", "Person"), "Tailnet login", chips, last, st], cls)


# Every person holds everyone through the default case on the tailnet grants page.
EVERYONE = role("everyone", locked=True, via="the default tailnet grant")
# Every enrolled machine holds fleet-machine through the default case on the machine grants page.
FLEET = role("fleet-machine", locked=True, via="the default machine grant")
SSO_GRAFANA_GRANT = role("sso-grafana", locked=True, via="machine grant monitoring-sso")


def principals_table(added=False):
    head = ('<thead><tr><th style="width:250px">Principal</th><th style="width:170px">Authenticates by</th>'
            '<th>Roles</th><th style="width:180px">Last matched</th><th class="r" style="width:190px">Status</th></tr></thead>')
    R = []
    # Hard case 2: enrolled, still pending, so it holds no role and every request is refused.
    R.append(row([name_cell("tamanu-iti-kiosk-14", "Fleet machine, pending"), "Enrolled key",
                  '<span class="sec2">none</span>', "3 minutes ago" + cap("report status"),
                  status("not authorised", "warning") + cap("3 requests refused")]))
    R.append(person("mei.tanaka", roles(EVERYONE, role("admin")), "4 minutes ago" + cap("declare maintenance")))
    R.append(person("rahul.verma", roles(EVERYONE, role("admin", locked=True)) + through(("admin", "admin")),
                    "1 hour ago" + cap("edit role notes")))
    R.append(person("sofia.alvarez", roles(EVERYONE, role("admin")), "yesterday" + cap("edit role restore-consumer")))
    R.append(person("tomas.wiremu", roles(role("everyone", struck=True, locked=True, via="the default tailnet grant"), role("admin", struck=True, locked=True))
                    + through(("admin", "admin")), "2 Nov 2026" + cap("edit role triage"), TOMAS_SUSPENDED, "off"))
    R.append(person("priya.nair", roles(EVERYONE, role("pm", locked=True)) + through(("pm", "pm")),
                    "3 hours ago" + cap("edit project details")))
    R.append(person("hana.sato", roles(EVERYONE, role("pm")), "yesterday" + cap("sign in to Tamanu")))
    R.append(person("aroha.ngata", roles(EVERYONE, role("triage", locked=True), role("maintenance-planner", locked=True))
                    + through(("triage", "oncall"), ("maintenance-planner", "harbour-maintenance")), "2 days ago" + cap("declare maintenance, harbour")))
    R.append(person("jonas.keller", roles(EVERYONE, role("triage", locked=True), role("restore-drill"))
                    + through(("triage", "oncall"), ("restore-drill", "until 25 Nov 2026")), "3 days ago" + cap("read incidents"),
                    status("role ends 25 Nov 2026", "warning") + cap("restore-drill")))
    R.append(person("lena.okafor", roles(EVERYONE, role("triage", locked=True)) + through(("triage", "oncall")),
                    "6 Oct 2026" + cap("read versions")))
    R.append(row([name_cell("incident-triage-bot", "MCP agent"), "Bearer token",
                  roles(role("triage"), role("notes")), "8 minutes ago" + cap("write note"), ""]))
    R.append(row([name_cell("status-digest-bot", "MCP agent"), "Bearer token",
                  roles(role("triage")), "2 hours ago" + cap("read incidents"), status("expires in 9 days", "warning")]))
    R.append(row([name_cell("vuln-review-2025", "MCP agent"), "Bearer token",
                  roles(role("triage", struck=True)), "1 Aug 2026" + cap("read vulnerabilities"),
                  status("token revoked") + cap("by sofia.alvarez, 2 Aug 2026")], "off"))
    R.append(row([name_cell("release-publisher", "CI workflow"), "GitHub Actions claim",
                  roles(role("releaser")), "2 hours ago" + cap("publish version 3.4.1"), ""]))
    R.append(row([name_cell("restore-operators", "Service"), "Tailnet tag" + cap("3 nodes"),
                  roles(role("restore-consumer")), "1 hour ago" + cap("consume replica, harbour") + cap("node pgro-restore-2"), ""]))
    R.append(row([name_cell("backup-verify-syd", "Service"), "Tailnet tag" + cap("1 node"),
                  roles(role("backup-verifier")), "20 minutes ago" + cap("report backup verification")
                  + cap("node backup-verify-syd-1"), ""]))
    R.append(row([name_cell("relay-syd-1", "Service"), "Enrolled key",
                  roles(role("relay")), "1 minute ago" + cap("connect cluster relay"), ""]))
    R.append(row([name_cell("ci-deploy-runner", "Service"), "Enrolled key",
                  roles(role("deploy-automation", struck=True)), "11 Oct 2026" + cap("edit Ansible variable"),
                  status("role suspended") + cap("deploy-automation, 12 Oct 2026")]))
    R.append(row([name_cell("tamanu-prod-db-3", "Fleet machine, tamanu-prod"), "Enrolled key",
                  roles(FLEET), "2 minutes ago" + cap("report status"),
                  status("new key", "warning") + cap("2 hours ago")]))
    outliers = [
        row([name_cell("backup-runner-syd", "Fleet machine, tamanu-prod"), "Enrolled key",
             roles(FLEET, role("sso-backup-runner")) + through(("sso-backup-runner", "until 9 Jan 2027")),
             "9 minutes ago" + cap("request identity token"), ""]),
        row([name_cell("tamanu-prod-web-1", "Fleet machine, tamanu-prod"), "Enrolled key",
             roles(FLEET, role("dns-and-tls")),
             "1 minute ago" + cap("report status"), ""]),
        row([name_cell("harbour-web-1", "Fleet machine, harbour"), "Enrolled key",
             roles(FLEET, role("dns-and-tls")),
             "1 minute ago" + cap("report status"), ""]),
        row([name_cell("grafana-syd-1", "Fleet machine, monitoring"), "Enrolled key",
             roles(FLEET, SSO_GRAFANA_GRANT) + cap("sso-grafana through machine grant monitoring-sso"),
             "1 minute ago" + cap("report status"), ""]),
        row([name_cell("grafana-syd-2", "Fleet machine, monitoring"), "Enrolled key",
             roles(FLEET, SSO_GRAFANA_GRANT) + cap("sso-grafana through machine grant monitoring-sso"),
             "2 minutes ago" + cap("report status"), ""]),
    ]
    # Warnings first (not authorised, expiring, role ending), then settled states (suspended, revoked).
    attention = ["tamanu-iti-kiosk-14", "tamanu-prod-db-3", "status-digest-bot", "jonas.keller", "tomas.wiremu", "vuln-review-2025", "ci-deploy-runner"]
    first = [r for n in attention for r in R if f">{n}" in r]
    R = first + [r for r in R if r not in first]
    assert sum("Tailnet login" in r for r in R) == PEOPLE_LISTED
    if added:
        R.insert(len(first), row([name_cell("grafana-sidecar", "MCP agent"), "Bearer token",
                                  roles(role("triage")), '<span class="sec2">never</span>', ""]))
    people = held_row(people_count(PEOPLE_HELD),
                      ["Tailnet login", roles(EVERYONE), "3 minutes ago" + cap("read status"), ""], PEOPLE_HELD)
    fleet = fleet_rows(5, outliers, ["Enrolled key", roles(FLEET), "1 minute ago" + cap("report status"), ""], surfaced=1)
    return f"<table>{head}<tbody>{''.join(R)}{people}{fleet}</tbody></table>"


def add_principal(kind=""):
    """The add form, below the list as on the shipped pages. Kind offers what is
    created in Canopy (CI workflow, Service, MCP agent); people and machines arrive
    on their own. Roles is a multi-select of role chips."""
    k = field("Kind", kind, 200, caret=True) if kind else field("Kind", "Choose a kind", 200, ph=True, caret=True)
    return ('<div class="row top" style="margin-top:16px">'
            + k + field("Name", "e.g. backup-audit-bot", ph=True, fw=True, mono=True)
            + field("Roles", "Choose roles", 300, ph=True, caret=True)
            + '<span class="btn c">Add principal</span></div>')


def filters():
    return ('<div class="row" style="margin:16px 0 12px">'
            + field("Search", "Name, login or node", ph=True, fw=True)
            + field("Kind", "All kinds", 180, caret=True)
            + field("Status", "All", 180, caret=True) + "</div>")


page("h-principals.html", "Principals, default view with the fleet and everyone-only people held back", "Principals",
     "<div>" + header("Principals", QP) + filters() + principals_table() + add_principal() + "</div>")


# ---- h-principal (release-publisher) and h-suspend ---------------------------


def facts(pairs):
    return '<div class="facts">' + "".join(
        f'<div><span class="cap">{k}</span><span class="body2">{v}</span></div>' for k, v in pairs) + "</div>"


def detail_head(name, kind, buttons):
    return (f'<div><span class="crumb">{svg("back")}Principals</span>'
            f'<div class="hdr" style="margin-top:8px"><div class="title"><h1 class="h4">{name}</h1>'
            f'<span class="chip o">{kind}</span></div><span class="grow"></span>{buttons}</div></div>')


def section(title, inner, action=""):
    return f"<div>{header(title, action)}<div class=\"paper\">{inner}</div></div>"


def held_roles(rows):
    """Roles a principal holds: the role, how it is held, since when, and when it
    last matched. A role held directly can be removed here."""
    body = ""
    for name, held, since, last in rows:
        act = f'<span class="iconbtn">{svg("del")}</span>' if held.startswith("Direct") else ""
        body += f'<tr><td>{role(name)}</td><td>{held}</td><td>{since}</td><td>{last}</td><td class="r">{act}</td></tr>'
    return ('<table class="top"><thead><tr><th style="width:280px">Role</th><th>Held</th>'
            '<th style="width:150px">Since</th><th style="width:150px">Last matched</th>'
            '<th class="r" style="width:60px"></th></tr></thead>'
            f'<tbody>{body}</tbody></table>'
            '<div class="row top" style="margin-top:16px">'
            + field("Role", "Choose a role", 280, ph=True, caret=True)
            + field("Until", "No end", 160, ph=True, caret=True)
            + field("Reason (optional)", "", fw=True)
            + '<span class="btn o">Add role</span></div>')


OFF = ' class="off"'


def credentials(rows):
    """A principal's credentials: what each must present, when it last matched,
    and its state or the actions on it. Add credential sits under the table."""
    body = "".join(
        f'<tr{OFF if off else ""}><td>{name}</td><td>{present}</td><td>{last}</td>'
        f'<td class="r">{end}</td></tr>'
        for name, present, last, end, off in rows)
    return ('<table class="top"><thead><tr><th style="width:210px">Credential</th><th>Must present</th>'
            '<th style="width:150px">Last matched</th><th class="r" style="width:200px"></th></tr></thead>'
            f'<tbody>{body}</tbody></table>'
            '<div class="row top" style="margin-top:16px">'
            + field("Kind", "Choose a kind", 280, ph=True, caret=True)
            + '<span class="btn o">Add credential</span></div>')


def actions(*labels):
    return '<span class="row" style="justify-content:flex-end;gap:8px">' + "".join(
        f'<span class="btn {"oe" if l == "Revoke" else "o"} s">{l}</span>' for l in labels) + "</span>"


def releaser_page():
    head = detail_head("release-publisher", "CI workflow", '<span class="btn oe">Suspend</span>')
    f = facts([("Authenticates by", "GitHub Actions claim"), ("Last matched", "2 hours ago, publish version 3.4.1"),
               ("Added", "12 Mar 2026 by mei.tanaka")])
    claims = ('<dl class="claims"><dt>issuer</dt><dd>token.actions.githubusercontent.com</dd>'
              '<dt>repository</dt><dd>beyondessential/bestool</dd>'
              '<dt>workflow</dt><dd>.github/workflows/release.yml</dd>'
              '<dt>environment</dt><dd>release</dd></dl>')
    creds = credentials([
        ("GitHub Actions claim", claims, "2 hours ago", actions("Edit", "Revoke"), False),
        ("Enrolled key", '<span class="mono">SHA256:9f2c 41d7 &hellip; e41a</span>',
         "30 Sep 2026", status("revoked") + cap("by mei.tanaka, 1 Oct 2026"), True),
    ])
    held = held_roles([("releaser", "Direct", "12 Mar 2026", "2 hours ago")])
    eff = ('<table><thead><tr><th>Permission</th><th style="width:240px">Role</th>'
           '<th style="width:150px">Last matched</th></tr></thead><tbody>'
           f'<tr><td>Write versions</td><td>{role("releaser")}</td><td>2 hours ago</td></tr>'
           f'<tr><td>Write artifacts</td><td>{role("releaser")}</td><td>2 hours ago</td></tr>'
           f'<tr><td>Read artifacts</td><td>{role("releaser")}</td><td>2 hours ago</td></tr>'
           f'<tr><td>Read versions</td><td>{role("releaser")}</td><td>5 days ago</td></tr>'
           '</tbody></table>')
    return (head + f + section("Credentials", creds)
            + section("Roles", held) + section("Effective permissions", eff))


page("h-principal.html", "Principal release-publisher: credentials, roles and effective permissions", "Principals",
     releaser_page())


def triage_page():
    head = detail_head("incident-triage-bot", "MCP agent", '<span class="btn oe">Suspend</span>')
    f = facts([("Authenticates by", "Bearer token"), ("Last matched", "8 minutes ago, write note"),
               ("Added", "2 Feb 2026 by sofia.alvarez")])
    creds = credentials([
        ("Bearer token" + cap("expires 2 Feb 2027"), '<span class="mono">canopy_mcp_&hellip;</span> issued 2 Feb 2026',
         "8 minutes ago", actions("Revoke"), False),
    ])
    held = held_roles([("triage", "Direct", "2 Feb 2026", "9 minutes ago"),
                       ("notes", "Direct", "2 Feb 2026", "8 minutes ago")])
    return head + f + section("Credentials", creds) + section("Roles", held)


SUSPEND = (
    '<div class="backdrop"><div class="dialog"><h2>Suspend incident-triage-bot?</h2><div class="content">'
    '<p class="d-text">Everything it does stops at once:</p>'
    '<ul><li>Read and write incidents, read vulnerabilities</li><li>Read and write notes</li></ul>'
    '<div style="margin-top:20px">' + field("Reason (optional)", "Posting incident notes in a loop", fw=True) + "</div>"
    f'<div class="check">{svg("cboff")}Also revoke its bearer token</div>'
    '<p class="cap" style="margin:0 0 0 28px">Revoke cannot be undone; Suspend can be lifted.</p>'
    '</div><div class="actions"><span class="btn">Cancel</span><span class="btn c" style="background:#d32f2f">Suspend</span></div></div></div>'
)

page("h-suspend.html", "Principal incident-triage-bot: Suspend confirmation open", "Principals", triage_page(), SUSPEND)


# ---- h-roles -------------------------------------------------------------




def roles_table():
    head = ('<thead><tr><th style="width:300px">Role</th><th style="width:260px">Members</th><th>Permissions</th>'
            '<th style="width:200px">Last matched</th></tr></thead>')

    def rr(name, members, perms, last, state="", cls=""):
        n = f'<a class="mono" href="#">{name}</a>' + state
        return row([n, members, perms, last], cls)
    R = [
        rr("admin", "2 direct, 2 through tailnet grant admin" + cap("including 1 suspended"), "Everything",
           "4 minutes ago" + cap("declare maintenance")),
        rr("pm", "1 direct, 1 through tailnet grant pm", "Write projects and Tamanu sign-in tokens",
           "3 hours ago" + cap("edit project details")),
        rr("everyone", f"{PEOPLE_TOTAL} through the default tailnet grant" + f'<div style="margin-top:4px">{show(PEOPLE_TOTAL)}</div>',
           "Read everything outside Access", "3 minutes ago" + cap("read status")),
        rr("releaser", "1 direct", "Read and write versions and artifacts",
           "2 hours ago" + cap("publish version 3.4.1")),
        rr("restore-consumer", "1 direct", "Read backups and restore replicas; write restore replica work, "
           "restore-health reports and identity tokens for backup-sts", "1 hour ago" + cap("consume replica, harbour")),
        rr("relay", "1 direct", "Write cluster relay connection", "1 minute ago" + cap("connect cluster relay")),
        rr("triage", "3 direct" + cap("including 1 with its token revoked") + "<div>3 through tailnet grant oncall</div>",
           "Read and write incidents, read vulnerabilities", "9 minutes ago" + cap("triage incident")),
        rr("notes", "1 direct", "Read and write notes", "8 minutes ago" + cap("write note")),
        rr("dns-and-tls", "2 direct", "Manage DNS names and TLS certificates",
           "3 hours ago" + cap("manage TLS certificate")),
        rr("sso-grafana", "2 through machine grant monitoring-sso", "Write identity tokens for grafana-sso",
           "14 minutes ago" + cap("request identity token")),
        rr("maintenance-planner", "1 through tailnet grant harbour-maintenance", "Write maintenance windows",
           "2 days ago" + cap("declare maintenance, harbour")),
        rr("backup-verifier", "1 direct", "Read backups, write backup reports", "20 minutes ago" + cap("report backup verification")),
        rr("restore-drill", "1 direct" + cap("until 25 Nov 2026"), "Read restore replicas, write restore replica work",
           '<span class="sec2">never</span>'),
        rr("sso-backup-runner", "1 direct" + cap("until 9 Jan 2027"), "Write identity tokens for backup-sts",
           "9 minutes ago" + cap("request identity token")),
        rr("auditor", '<span class="sec2">none</span>', "Read audit log, roles and principals", '<span class="sec2">never</span>'),
        rr("deploy-automation", "1 direct", "Write Ansible variables and maintenance windows", "11 Oct 2026" + cap("edit Ansible variable"),
           suspended_beside("sofia.alvarez", "12 Oct 2026", "Deploys moved to Ansible runs"), "off"),
    ]
    fleet = row(['<a class="mono" href="#">fleet-machine</a>',
                 f"{FLEET_TOTAL} through the default machine grant" + cap(f"in {FLEET_GROUPS} groups")
                 + f'<div style="margin-top:4px">{show(FLEET_TOTAL)}</div>',
                 "Write status and vulnerability reports, read Ansible variables",
                 "1 minute ago" + cap("report status")], "held")
    return f"<table>{head}<tbody>{''.join(R)}{fleet}</tbody></table>"


def add_role():
    return ('<div class="row top" style="margin-top:16px">'
            + field("Name", "e.g. backup-auditor", ph=True, fw=True, mono=True)
            + field("Start from", "Empty", 220, caret=True)
            + '<span class="btn c">Add role</span></div>')


page("h-roles.html", "Roles list", "Roles",
     "<div>" + header("Roles", QP)
     + '<div class="row" style="margin:16px 0 12px">' + field("Search", "Role or member", ph=True, fw=True) + "</div>"
     + roles_table() + add_role() + "</div>")


# ---- h-role (restore-consumer) -----------------------------------------------

VERBS = ["Read", "Write"]
# noun: (accepted verbs, checked verbs). A section row has None. Read and Write are the only
# verbs; an action that once had a verb of its own is a noun of its own, written.
NOUNS = [
    ("Fleet", None),
    ("Groups", ("Read Write", "")),
    ("Projects", ("Read Write", "")),
    ("Machines", ("Read Write", "")),
    ("Applications", ("Read Write", "")),
    ("Status", ("Read", "")),
    ("Status reports", ("Write", "")),
    ("Maintenance windows", ("Read Write", "")),
    ("Ansible variables", ("Read Write", "")),
    ("Secret Ansible values", ("Read Write", "")),
    ("Tamanu sign-in tokens", ("Read Write", "")),
    ("Cluster relay connection", ("Write", "")),
    ("Names and certificates", None),
    ("DNS names", ("Read Write", "")),
    ("TLS certificates", ("Read Write", "")),
    ("Backups and restores", None),
    ("Backups", ("Read Write", "Read")),
    ("Backup reports", ("Write", "")),
    ("Restore replicas", ("Read Write", "Read")),
    ("Restore replica work", ("Write", "Write")),
    ("Restore-health reports", ("Write", "Write")),
    ("Releases", None),
    ("Versions", ("Read Write", "")),
    ("Artifacts", ("Read Write", "")),
    ("Monitoring", None),
    ("Incidents", ("Read Write", "")),
    ("Vulnerabilities", ("Read Write", "")),
    ("Vulnerability reports", ("Write", "")),
    ("Vulnerability triage decisions", ("Read Write", "")),
    ("Notes", ("Read Write", "")),
    ("Access", None),
    ("Principals", ("Read Write", "")),
    ("Roles", ("Read Write", "")),
    ("Grants", ("Read Write", "")),
    ("Audit log", ("Read", "")),
    ("Identity tokens for backup-sts", ("Write", "Write")),
    ("Identity tokens for grafana-sso", ("Write", "")),
]


def matrix():
    head = '<thead><tr><th>Noun</th>' + "".join(f'<th class="verb">{v}</th>' for v in VERBS) + '</tr></thead>'
    rows = []
    for noun, spec in NOUNS:
        if spec is None:
            rows.append(f'<tr class="sect"><td colspan="{len(VERBS) + 1}">{noun}</td></tr>')
            continue
        accepted, checked = spec
        cells = ""
        for v in VERBS:
            if v.replace(" ", "_") not in accepted.split():
                cells += '<td class="cell"></td>'
            elif v in checked.split():
                cells += f'<td class="cell">{svg("cbon", "on")}</td>'
            else:
                cells += f'<td class="cell">{svg("cboff", "off")}</td>'
        cls = "" if checked else ' class="muted"'
        rows.append(f'<tr{cls}><td class="noun">{noun}</td>{cells}</tr>')
    return f'<table class="matrix">{head}<tbody>{"".join(rows)}</tbody></table>'


def role_page():
    head = (f'<div><span class="crumb">{svg("back")}Roles</span>'
            '<div class="hdr" style="margin-top:8px"><div class="title"><h1 class="h4">restore-consumer</h1></div>'
            f'<span class="grow"></span>{QP}<span class="btn oe">Suspend</span><span class="btn oe">Delete</span></div></div>')
    f = facts([("Members", "1 direct"), ("Last matched", "1 hour ago, consume replica, harbour"),
               ("Changed", "10 Nov 2026 by sofia.alvarez")])
    members = ('<table><thead><tr><th style="width:260px">Principal</th><th>Held</th>'
               '<th style="width:150px">Since</th><th style="width:150px">Last matched</th>'
               '<th class="r" style="width:60px"></th></tr></thead><tbody>'
               f'<tr><td>{name_cell("restore-operators", "Service, Tailnet tag")}</td><td>Direct</td>'
               f'<td>10 Nov 2026</td><td>1 hour ago</td><td class="r"><span class="iconbtn">{svg("del")}</span></td></tr>'
               '</tbody></table>')
    add_member = ('<div class="row top" style="margin-top:16px">'
                  + field("Principal", "Choose a principal", 300, ph=True, caret=True)
                  + '<span class="btn o">Add member</span></div>')
    return head + f + section("Permissions", matrix()) + section("Members", members + add_member)


page("h-role.html", "Role restore-consumer: permissions and members", "Roles", role_page())


# ---- h-query-permissions ---------------------------------------------------------


def query_permissions():
    def sel(value):
        return f'<span class="sel">{value}{svg("caret")}</span>'
    q = f'<p class="q">Who can {sel("write")} {sel("restore replica work")}?</p>'
    head = ('<thead><tr><th style="width:280px">Principal</th><th style="width:240px">Role</th><th>Held</th>'
            '<th class="r" style="width:170px">Last did this</th></tr></thead>')

    def ans(cells, cls=""):
        c = f' class="{cls}"' if cls else ""
        return (f"<tr{c}>" + "".join(f"<td>{x}</td>" for x in cells[:-1])
                + f'<td class="r">{cells[-1]}</td></tr>')
    never = '<span class="sec2">never</span>'
    R = [
        ans([name_cell("restore-operators", "Service, Tailnet tag"), roles(role("restore-consumer")),
             "Direct", "1 hour ago"]),
        ans([name_cell("jonas.keller@example.org", "Person, Tailnet login"), roles(role("restore-drill")),
             "Direct" + cap("until 25 Nov 2026"), never]),
        ans([name_cell("mei.tanaka@example.org", "Person, Tailnet login"), roles(role("admin")), "Direct", never]),
        ans([name_cell("sofia.alvarez@example.org", "Person, Tailnet login"), roles(role("admin")), "Direct", never]),
        ans([name_cell("rahul.verma@example.org", "Person, Tailnet login"), roles(role("admin", locked=True)),
             grant_held("admin"), never]),
    ]
    suspended = (f'<tr class="sect"><td colspan="4">Suspended</td></tr>'
                 + ans([name_cell("tomas.wiremu@example.org", "Person, Tailnet login") + f'<div style="margin-top:4px">{TOMAS_SUSPENDED}</div>',
                        roles(role("admin", struck=True, locked=True)), grant_held("admin"), never], "off"))
    foot = (f'<p class="cap" style="margin-top:8px">None of the {PEOPLE_HELD} people holding only '
            f'<span class="mono">everyone</span> or the {FLEET_TOTAL} fleet machines.</p>')
    answer = f"<table>{head}<tbody>{''.join(R)}{suspended}</tbody></table>{foot}"
    return ("<div>" + header("Query permissions") + q + "</div><div>"
            + '<p class="sub2" style="margin-bottom:8px">5 principals can write restore replica work</p>'
            + answer + "</div>")


page("h-query-permissions.html", "Query permissions: who can write restore replica work", "Principals",
     f'<div><span class="crumb">{svg("back")}Principals</span></div>' + query_permissions())


# ---- h-token-minted ------------------------------------------------------------

MINTED = (
    '<div class="backdrop"><div class="dialog"><h2><span class="mono">grafana-sidecar</span> added</h2><div class="content">'
    '<p class="d-text">Copy the token now. It is shown once.</p>'
    '<div class="secret"><div class="box">canopy_mcp_q8Vn2LxT0cRk4Yw7Hs1Pz9MbE3uJa6Df</div>'
    f'<span class="btn o" role="button" aria-label="Copy token">{svg("copy")}Copy</span></div>'
    '<div class="facts" style="margin-top:20px">'
    f'<div><span class="cap">Roles</span><span class="body2">{role("triage")}</span></div>'
    '<div><span class="cap">Expires</span><span class="body2">11 Nov 2027</span></div></div>'
    '</div><div class="actions"><span class="btn">Done</span></div></div></div>'
)

page("h-token-minted.html", "Principals: MCP agent grafana-sidecar added, token shown once", "Principals",
     "<div>" + header("Principals", QP) + filters() + principals_table(added=True) + add_principal("MCP agent") + "</div>", MINTED)


# ---- h-grants and h-grant-edit -------------------------------------------------
# The same people hold the same grant roles as on the other pages: rahul and tomas
# admin, priya pm, aroha, jonas and lena triage through oncall, aroha
# maintenance-planner through harbour-maintenance. incident-watch is suspended, and ops-desk and incident-desk
# has no grant, so their people hold only everyone and sit in the held-back count. Every person
# holds everyone through the default case, the table's last row.

CAPABILITY = "bes.au/cap/canopy"
DESTINATION = "tag:server-canopy"


def holders(n, note=""):
    if not n:
        return '<span class="sec2">none</span>' + cap(note)
    return f'<a href="#">{n} principal{"" if n == 1 else "s"}</a>' + cap(note)


def sources(*srcs):
    return "".join(f'<div class="mono">{x}</div>' for x in srcs)


# A grant's condition on the capability value: a key equals a value, or a list key
# contains one. Each grant has exactly one.
GRANT_CONDITIONS = {
    "admin": ("admin", "equals", "true"),
    "pm": ("pm", "equals", "true"),
    "oncall": ("roles", "contains", '"triage"'),
    "harbour-maintenance": ("team", "equals", '"harbour"'),
    "incident-watch": ("incident-watch", "equals", "true"),
}


# What each grant's condition matches: its sources as the policy writes them, and
# how many principals hold roles through it. The table and the edit dialog both read this.
GRANT_REACH = {
    "admin": (["group:canopy-admins"], 2),
    "pm": (["priya.nair@example.org"], 1),
    "oncall": (["group:oncall"], 3),
    "harbour-maintenance": (["group:harbour-ops"], 1),
    "incident-watch": (["autogroup:member"], 0),
}


def condition(key, op, value):
    sym = "=" if op == "equals" else "contains"
    return f'<span class="mono">{key}</span> {sym} <span class="mono">{value}</span>'


def grants_table():
    head = ('<thead><tr><th style="width:280px">Name</th><th style="width:220px">Condition</th><th>Sources</th>'
            '<th style="width:230px">Roles given</th><th style="width:180px">Principals</th>'
            '<th style="width:120px">Last used</th><th class="r" style="width:70px"></th></tr></thead>')

    def gr(name, chips, note, last, suspended=()):
        srcs, n = GRANT_REACH[name]
        n = 0 if suspended else n
        k = f'<span class="sub2">{name}</span>' + (suspended_beside(*suspended) if suspended else "")
        return row([k, condition(*GRANT_CONDITIONS[name]), sources(*srcs), roles(*chips), holders(n, note), last,
                    actions("Edit")], "off" if suspended else "")
    R = [
        gr("admin", [role("admin")], "including 1 suspended", "1 hour ago"),
        gr("pm", [role("pm")], "", "3 hours ago"),
        gr("oncall", [role("triage")], "", "2 days ago"),
        gr("harbour-maintenance", [role("maintenance-planner")], "", "2 days ago"),
        gr("incident-watch", [role("triage", struck=True)], f"{PEOPLE_TOTAL} people if resumed", "20 Oct 2026",
           ("sofia.alvarez", "21 Oct 2026")),
    ]
    default = row(['<span class="sub2">Default</span>' + cap("every tailnet login"), '<span class="sec2">none</span>',
                   '<span class="sec2">any</span>', roles(role("everyone")), holders(PEOPLE_TOTAL), "3 minutes ago",
                   actions("Edit")])
    return f'<table class="top">{head}<tbody>{"".join(R)}{default}</tbody></table>'


def uncovered():
    head = ('<thead><tr><th style="width:260px">Value</th><th>Sources</th>'
            '<th class="r" style="width:140px"></th></tr></thead>')
    body = row([condition("ops-desk", "equals", "true"), sources("group:ops-desk"),
                '<span class="btn o s">Add grant</span>'])
    body += row([condition("roles", "contains", '"notes"'), sources("group:incident-desk"),
                 '<span class="btn o s">Add grant</span>'])
    body = body.replace('<td><span class="btn', '<td class="r"><span class="btn')
    return "<div>" + header("Uncovered values") + f"<table>{head}<tbody>{body}</tbody></table></div>"


def grants_page():
    return ("<div>" + header("Tailnet grants", '<span class="btn o">Edit in Tailscale</span>',
                             '<span class="btn c">Add grant</span>')
            + facts([("Capability", f'<span class="mono">{CAPABILITY}</span>'),
                     ("Destination", f'<span class="mono">{DESTINATION}</span>'),
                     ("Policy read", "40 seconds ago")])
            + '<div style="margin-top:16px">' + grants_table() + "</div></div>" + uncovered())


page("h-grants.html", "Tailnet grants, with one suspended and two uncovered values", "Tailnet grants", grants_page())


def grant_role_row(name):
    return ('<div class="rolerow">'
            + field("Role", role(name), 280, caret=True)
            + f'<span class="iconbtn" style="margin-top:2px">{svg("del")}</span></div>')


def grant_edit(name, rows):
    key, op, value = GRANT_CONDITIONS[name]
    cond = ('<div class="cap" style="margin:16px 0 0">Condition</div><div class="rolerow" style="margin-top:4px">'
            + field("Key", key, 190, mono=True) + field("Operator", "=" if op == "equals" else op, 150, caret=True)
            + field("Value", value, 190, mono=True) + "</div>")
    srcs, n = GRANT_REACH[name]
    cond += (f'<div class="cap" style="margin-top:4px">Matches <span class="mono">{", ".join(srcs)}</span>, '
             f'{n} principal{"" if n == 1 else "s"} today</div>')
    return ('<div class="backdrop"><div class="dialog"><h2>Edit tailnet grant</h2><div class="content">'
            + field("Name", name, fw=True) + cond
            + '<div class="cap" style="margin:16px 0 0">Roles</div>' + rows
            + '<div style="margin-top:12px"><span class="btn o s">Add role</span></div>'
            '</div><div class="actions"><span class="btn oe">Delete</span><span class="btn oe">Suspend</span><span class="grow"></span>'
            '<span class="btn">Cancel</span><span class="btn c">Save</span></div></div></div>')


page("h-grant-edit.html", "Tailnet grants: harbour-maintenance edit open", "Tailnet grants", grants_page(),
     grant_edit("harbour-maintenance", grant_role_row("maintenance-planner")))


# ---- h-machine-grants ----------------------------------------------------
# Machine grants give roles to enrolled machines by one condition on a machine
# field, evaluated live: a machine holds the roles while its fields match. The
# default case gives fleet-machine to every enrolled machine. monitoring-sso gives
# sso-grafana to the two grafana machines in group monitoring; production-dns is
# suspended. The web machines hold dns-and-tls directly, as on the principals list.

MACHINES_PRODUCTION = 31


def machine_grants_table():
    head = ('<thead><tr><th style="width:280px">Name</th><th style="width:260px">Condition</th>'
            '<th>Roles given</th><th style="width:200px">Machines</th>'
            '<th style="width:140px">Last used</th><th class="r" style="width:70px"></th></tr></thead>')

    def mg(name, cond, chips, machines, last, suspended=(), cls=""):
        k = f'<span class="sub2">{name}</span>' + (suspended_beside(*suspended) if suspended else "")
        return row([k, cond, roles(*chips), machines, last, actions("Edit")], "off" if suspended else cls)
    R = [
        mg("monitoring-sso", condition("group", "equals", "monitoring"), [role("sso-grafana")],
           f'<a href="#">2 machines</a>', "1 minute ago"),
        mg("production-dns", condition("rank", "equals", "production"), [role("dns-and-tls", struck=True)],
           '<span class="sec2">none</span>' + cap(f"{MACHINES_PRODUCTION} machines if resumed"), "2 Oct 2026",
           ("mei.tanaka", "3 Oct 2026", "Moved to direct holdings on the web machines")),
    ]
    default = row(['<span class="sub2">Default</span>' + cap("every enrolled machine"), '<span class="sec2">none</span>',
                   roles(role("fleet-machine")), f'<a href="#">{FLEET_TOTAL} machines</a>' + cap(f"in {FLEET_GROUPS} groups"),
                   "1 minute ago", actions("Edit")])
    return f'<table class="top">{head}<tbody>{"".join(R)}{default}</tbody></table>'


def machine_grants_page():
    return ("<div>" + header("Machine grants", '<span class="btn c">Add grant</span>')
            + '<div style="margin-top:16px">' + machine_grants_table() + "</div></div>")


page("h-machine-grants.html", "Machine grants, with one suspended and the default case", "Machine grants",
     machine_grants_page())


# ---- h-self-confirm ------------------------------------------------------

# rahul.verma holds `everyone` through the default grant and `admin` only through the grant `admin`.
# What they lose is `admin` minus `everyone`: every write, and all of Access.
SELF_LOSS = [
    "Access: roles, principals, the audit log and identity tokens",
    "Groups, projects and Tamanu sign-in",
    "Machines and applications",
    "Status, maintenance windows, Ansible variables and the cluster relay",
    "DNS names and TLS certificates",
    "Backups and restore replicas",
    "Versions and artifacts",
    "Incidents, vulnerabilities and notes",
]

SELF_CONFIRM = (
    '<div class="backdrop"><div class="dialog"><h2>Lose admin?</h2>'
    '<div class="content"><p class="d-text">Removing <b class="mono">admin</b> from grant <b class="mono">admin</b> '
    'leaves you with what <span class="mono">everyone</span> gives. You lose write on:</p>'
    '<ul>' + "".join(f"<li>{x}</li>" for x in SELF_LOSS) + '</ul>'
    '<p class="cap" style="margin-top:12px">tomas.wiremu also holds admin through this grant and loses it too.</p>'
    '</div><div class="actions"><span class="btn">Back</span>'
    '<span class="btn ce">Save and lose access</span></div></div></div>'
)

page("h-self-confirm.html", "Tailnet grants: rahul.verma removes admin from grant admin, confirmation open",
     "Tailnet grants", grants_page(), SELF_CONFIRM)

print("built", sorted(p.name for p in MOCKUPS.glob("h-*.html")))
