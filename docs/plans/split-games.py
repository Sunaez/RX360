#!/usr/bin/env python3
"""Reads every handler on the Nucleus hub and says which ones RX360 could offer by itself.

    python3 -I split-games.py <folder to keep handlers in> <file to write>

Nothing in a handler is ever run. Only new versions are fetched. Part of split-screen.md."""
import collections, concurrent.futures, io, json, os, re, sys, urllib.request, zipfile

HUB = 'https://hub.splitscreen.me'
LIMIT = 64 << 20

# A sentence of the notes with one of these is not for somebody with a controller.
SKIP = re.compile(r'\bend key\b|\bctrl|keyboards?\b|\bmice\b|\bmouse\b|\bmkb\b|nucleus|lock(ing|ed)? the input|unlock|patreon|splitscreen\.me|custom resolution|'
                  r'nvidia|\bfps\b|alt.?tab|unfocus|showcase|tutorial:|https?:|discord|save path|performance|have its own|has its own|graphic|handler notes', re.I)
WORDS = [(r'\bin one instance\b', 'on one side'), (r'\bin the others?( instances?)?\b', 'on the others'), (r'\bin all (the )?instances\b', 'on every side'),
         (r'\b(the )?other instances\b', 'the others'), (r'\binstances\b', 'copies'), (r'\binstance\b', 'copy')]
MEET = re.compile(r'\b(join|host|invite|connect|lobby|lan|server|session|match)', re.I)


def get(url):
    with urllib.request.urlopen(urllib.request.Request(url, headers={'User-Agent': 'split-games'}), timeout=60) as r:
        b = r.read(LIMIT + 1)
    if len(b) > LIMIT:
        raise ValueError('too large')
    return b


def handler(keep, x):
    name = f"{x['_id']}-{x['currentVersion']}.nc"
    if not re.fullmatch(r'[\w.-]+', name):
        raise ValueError('odd name')
    path = os.path.join(keep, name)
    if not os.path.exists(path):
        b = get(f"{HUB}/cdn/storage/packages/{x['currentPackage']}/original/handler-{x['_id']}-v{x['currentVersion']}.nc?download=true")
        with open(path + '.part', 'wb') as f:
            f.write(b)
        os.replace(path + '.part', path)
    z = zipfile.ZipFile(path)
    js = next(n for n in z.namelist() if n.lower().endswith('handler.js'))
    return z.read(js).decode('utf8', 'replace'), z.namelist()


def sentences(text):
    text = re.sub(r'\s+', ' ', re.sub(r'\b(IMPORTANT|WARNING|NOTE)\b\s*:?|^\s*[+*-]\s', ' ', text, flags=re.M))
    return re.split(r'(?<=[.!?])\s+(?=[A-Z\d])', text.strip())


def notes(*texts):
    """What is said about meeting in the game, without what is about Nucleus, mice and keyboards."""
    for t in texts:
        s = ' '.join(s for s in sentences(t) if not SKIP.search(s)).strip()
        if MEET.search(s):
            for a, b in WORDS:
                s = re.sub(a, b, s, flags=re.I)
            return s
    return ''


def read(x, raw, files):
    # Without comments, but with the texts.
    s = re.sub(r'("(?:\\.|[^"\\\n])*"|\'(?:\\.|[^\'\\\n])*\')|//[^\n]*|/\*.*?\*/', lambda m: m[1] or '', raw, flags=re.S)
    value = lambda k: (re.findall(r'\bGame\.' + re.escape(k) + r'\s*=\s*([^;\n]+)', s) or [''])[-1].strip()
    on = lambda *k: any(value(i).lower() == 'true' for i in k)
    text = lambda k: value(k).strip('"\'')
    own = (re.search(r'Game\.Description\s*=\s*(.*?);\s*\n', s, re.S) or ['', ''])[1]
    own = ' '.join(re.findall(r'"((?:\\.|[^"\\])*)"', own)).replace('\\n', ' ').replace('\\"', '"')
    hub = x.get('description') or ''
    said = own + ' ' + hub
    every = s + ' ' + said
    has = lambda p, t: bool(re.search(p, t, re.I))

    no = []
    if not (x.get('playableControllers') or on('ProtoInput.XinputHook', 'Hook.XInputEnabled', 'ProtoInput.UseDinputRedirection', 'UseX360ce') or value('XInputPlusDll') not in ('', '[]')):
        no.append('no controllers')
    if has(r'UseEACBypass\s*=\s*true|anti.?cheat|easyanticheat|battleye|eac bypass|without eac', every):
        no.append('anti-cheat')
    if has(r'UseSteamStubDRMPatcher\s*=\s*true|UseSteamless\s*=\s*true|online-?fix|\bcrack', every):
        no.append('copy protection')
    if on('LaunchAsDifferentUsers', 'LaunchAsDifferentUsersAlt', 'LaunchAsAdmin', 'RequiresAdmin') or 'runas' in s:
        no.append('administrator or other accounts')
    if has(r'WebClient|DownloadFile|DownloadString|DownloadManager|https?://[^"\s]*\.(zip|exe|rar|7z|dll)', s):
        no.append('fetches something by itself')
    if has(r'\b(install|download|get)\b[^.]{0,60}\b(mod|mods|patch|bepinex|redux|version)\b|\brequires? [^.]{0,60}\bmods?\b|mod ?loader|you need to (download|install)|nexusmods|moddb', said):
        no.append('needs a mod')
    if on('LockInputAtStart') or has(r'even gamepad instances|(gamepad|controller)s?[^.]{0,40}press(ing)? (the )?end\b|must (use|have) a? ?(mouse|keyboard)', said):
        no.append('needs a mouse or keyboard')

    also = []
    if on('PromptBetweenInstances', 'PromptAfterFirstInstance', 'PromptBeforeProcessGrab', 'GoldbergLobbyConnect'):
        also.append('asks in between')
    if any(re.search(r'\.(exe|bat|cmd|ps1|vbs|msi)$', f, re.I) for f in files) or has(r'RunAdditionalFiles\(|Process\.Start|CMDLaunch\s*=\s*true|CMDBatch(Before|After)\s*=', s):
        also.append('brings programs')
    if has(r'close steam|steam (must|has to|needs to|should) be closed|exit steam', said):
        also.append('Steam closed')
    if on('NeedSteamClient') or has(r'requires steam to be (open|running)|steam (must|has to|needs to) be (open|running)|with steam open', said):
        also.append('Steam open')
    if on('UseGoldberg') or on('NeedsSteamEmulation'):
        also.append('stand-in for Steam')
    if 'Game.AddOption(' in s:
        also.append('has choices')
    steam = text('SteamID')
    return dict(name=x.get('gameName') or x['title'], handler=x['title'], players=x.get('maxPlayers'), downloads=x.get('downloadCount', 0), version=x['currentVersion'],
                date=str(x.get('lastPublicationAt') or x.get('createdAt') or '')[:10], steam=steam if steam.isdigit() else '', program=text('ExecutableName'),
                no=no, also=also, notes=notes(own, hub))


def main(keep, out):
    os.makedirs(keep, exist_ok=True)
    feed = json.loads(get(HUB + '/api/v1/allhandlers'))
    feed = feed if isinstance(feed, list) else next(v for v in feed.values() if isinstance(v, list))

    def one(x):
        try:
            return read(x, *handler(keep, x))
        except Exception as e:
            print('left out:', x.get('title'), e, file=sys.stderr)
    with concurrent.futures.ThreadPoolExecutor(5) as pool:
        rows = sorted(filter(None, pool.map(one, feed)), key=lambda r: -r['downloads'])
    with open(out, 'w', encoding='utf8', newline='\n') as f:
        f.write('Game\tCan\tPlayers\tSteam number\tProgram\tWhy not, or what else\tVersion\tDate\n')
        for r in sorted(rows, key=lambda r: r['name'].lower()):
            f.write('\t'.join(re.sub(r'\s+', ' ', str(v)) for v in (r['name'], 'no' if r['no'] else 'yes', r['players'], r['steam'], r['program'], ', '.join(r['no'] or r['also']), r['version'], r['date'])) + '\n')
    yes = [r for r in rows if not r['no']]
    count = lambda k, l: dict(collections.Counter(w for r in l for w in r[k]).most_common())
    print(len(rows), 'handlers,', len(yes), 'can. Steam number:', sum(bool(r['steam']) for r in yes), ' says how to meet:', sum(bool(r['notes']) for r in yes))
    print('why not:', count('no', rows)); print('what else:', count('also', yes))
    return rows


if __name__ == '__main__':
    main(*sys.argv[1:3])
