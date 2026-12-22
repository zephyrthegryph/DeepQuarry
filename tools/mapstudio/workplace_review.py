"""Render a stratified seed sheet with MapStudio sprites from native expedition plans."""
import json
import random
import sys
from pathlib import Path
from functools import lru_cache
from PIL import Image, ImageDraw
from sprites import SpriteIndex
from station_sprites import export

src, dest = map(Path, sys.argv[1:3])
dest.mkdir(exist_ok=True, parents=True)
idx = SpriteIndex.__new__(SpriteIndex)
idx.types = {}
idx.constants = {}
sprites = json.loads((src.parent/'sprites.json').read_text()) if (src.parent/'sprites.json').exists() else export(SpriteIndex())


@lru_cache(None)
def frame(sheet, state, direction=2):
    atom = '/obj/render_' + str(len(idx.types))
    tint = {'tiled/red':'#aa5f61','tiled/yellow':'#a07640'}.get(state, '#ffffff')
    if state in ('tiled/red','tiled/yellow'):
        state = 'white'
    idx.types[atom] = dict(icon='icons/' + sheet + '.dmi', icon_state=state, dir=str(direction), color=tint)
    im = idx.frame(atom)
    if im is None:
        raise ValueError((sheet, state))
    return im


def render(plan, common=None):
    tiles = {(x,y):(style,d) for y,row in plan['tile_rows'] for x,style,_,_,d in row}
    xs,ys = zip(*tiles)
    if common:
        bx,by = plan['anchors']['bulkhead']
        xs,ys = zip(*((bx+dx,by+dy) for dx,dy in common))
    left,top = min(xs)-1,max(ys)+1
    canvas = Image.new('RGBA', ((max(xs)-left+2)*32,(top-min(ys)+2)*32), '#07111a')

    def put(x,y,*args):
        im = frame(*args)
        canvas.alpha_composite(im, ((x-left)*32,(top-y)*32+32-im.height))
    for (x,y),(style,d) in tiles.items():
        if style == 'wall':
            put(x,y,'turf/walls','0')
        elif style in ('glass','grate'):
            put(x,y,'obj/structures','rwindow-full' if style=='glass' else 'latticefull')
        else:
            sheet, state = {
                'wood':('wood_vr','wood'), 'carpet':('carpet','carpet'),
                'carpet/blue':('carpet','blucarpet'), 'grass':('grass','grass0'),
                'bluegrid':('circuit','bcircuit'), 'tiled/neutral':('tiles','neutral'),
                'hydro':('tiles','hydrofloor')
            }.get(style, ('tiles',style))
            put(x,y,'turf/flooring/'+sheet,state)
            if d:
                put(x,y,'obj/doors/doorint','door_closed',d)
    colors = dict(medical='#6a97b0', ai='#3366cc', engineering='#b95a00',
                  logistics='#c9a344', command='#46698c', docking='#4c535b')
    zones = {(x,y):(room,owner) for y,row in plan['tile_rows'] for x,style,room,owner,d in row
             if style not in ('wall','glass','grate') and not d}
    def decal(x,y,state,d,color):
        im=frame('turf/flooring/decals',state,d)
        from PIL import ImageChops
        layer=ImageChops.multiply(im,Image.new('RGBA',im.size,color))
        canvas.alpha_composite(layer,((x-left)*32,(top-y)*32))
    paint = ImageDraw.Draw(canvas)
    for y,row in plan['tile_rows']:
        for x,style,room,owner,d in row:
            if room == 'Maintenance' and not d:
                neighbors = [(x,y+1,1),(x,y-1,2),(x+1,y,4),(x-1,y,8)]
                exits = sum(zones.get((a,b), ('',))[0] == room for a,b,_ in neighbors)
                edge = next((f for a,b,f in neighbors if tiles.get((a,b), ('',))[0]=='wall'),None)
                if exits > 2:
                    decal(x,y,'delivery',2,'#977138')
                elif edge and (x+y)%4 == 0:
                    decal(x,y,'warning_dust',edge,'#b98944')
                continue
            if (x,y) not in zones or d or room in ('Link','Bypass'):
                continue
            i,j = (x-left)*32,(top-y)*32
            if room=='Transfer':
                bx,by=plan['anchors']['bulkhead']
                ox,oy=plan['anchors']['outer']
                if x==bx==ox or y==by==oy:
                    heading=(1 if oy>by else 2) if ox==bx else (4 if ox>bx else 8)
                    decal(x,y,'spline_plain' if (abs(ox-x)+abs(oy-y))%4 else 'arrow_single',heading,'#78c7cf')
            for dx,dy in ((1,0),(-1,0),(0,1),(0,-1)):
                if zones.get((x+dx,y+dy)) != (room,owner):
                    if room in ('Transfer bay','Dock floor','Staging','Breakers','Casting'):
                        decal(x,y,'warning',{(1,0):4,(-1,0):8,(0,1):1,(0,-1):2}[dx,dy],'#cfa44d')
                        continue
                    u,v = i+16+dx*14,j+16-dy*14
                    paint.line((u-abs(dy)*16,v-abs(dx)*16,u+abs(dy)*16,v+abs(dx)*16), colors[owner],4)
    rooms={(x,y):room for y,row in plan['tile_rows'] for x,style,room,_,d in row if not d}
    for (x,y),(_,d) in tiles.items():
        if not d: continue
        for dx,dy,facing in ([(0,1,2),(0,-1,1)] if d<4 else [(1,0,8),(-1,0,4)]):
            pos=x+dx,y+dy
            if rooms.get(pos)=='Maintenance': decal(*pos,'warning',facing,'#e4ba36')
            if rooms.get(pos)=='Concourse': decal(*pos,'arrow_single',facing,'#8ed7dc')
    for x,y,item,d,*extra in plan['fixtures']:
        if item in ('pallet','supply_crate','freight_cart'): decal(x,y,'loadingarea',2,'#c4a340')
        if item in ('sleeper','operating_table','anesthetic','iv_stand'): decal(x,y,'outline',2,'#51b6c6')
        if item in ('autolathe','air_canister','chem_dispenser','server_rack'): decal(x,y,'warning',d,'#f5d462')
        if item in ('filing_cabinet','water_cooler','sink','coffee_vendor','snack_vendor','microwave'):
            decal(x,y,'outline',2,'#789a95')
        if item in ('sales_case','stockroom','shelf','equipment_recharger','engineering_vendor','medical_locker','fridge','power_monitor','cargo_console','workbench'):
            decal(x,y,'outline',2,'#97b7bf')
        sprite = sprites[item]
        put(x,y,sprite['icon_file'][6:-4],sprite['icon_state'],d)
        if sprite['icon_state']=='computer':
            put(x,y,'obj/computer',dict(engineering_console='power_monitor',command_console='comm',crew_monitor='crew',power_monitor='power_monitor',cargo_console='supply',medical_console='medcomp').get(item,'generic'),d)
    for x,y,item,d,*extra in plan['fixtures']:
        if not extra: continue
        for n,key in enumerate(extra[0]):
            sprite=sprites[key]
            im=frame(sprite['icon_file'][6:-4],sprite['icon_state'])
            dx,dy=((6,-3) if n else (-6,3)) if len(extra[0])>1 else (0,0)
            canvas.alpha_composite(im,((x-left)*32+dx,(top-y)*32+dy))
    for key,(x,y) in plan['anchors'].items():
        if key == "freight":
            put(x,y,'turf/shuttle_parts','platform')
        if key.startswith('display') and key[-1].isdigit():
            offer = dict(fuel=('propellant','weldpack','industrial_welder'),power=('supercell','insulated','electrical'),
                         inn=('waffles','omelette','slippers'),workshop=('parts_tool','bluespace_tool','bluespace_beaker'),
                         foundry=('plasteel','durasteel','crystal'),armory=('vest','taser','combathelmet'),
                         canteen=('cheeseburger','fries','cup'),clinic=('burnkit','clotting','diagnostic'))
            stock=sprites[offer[plan['metadata']['service']][int(key[-1])-1]]
            put(x,y,stock['icon_file'][6:-4],stock['icon_state'])
        if key == "register":
            put(x,y,'mob/robot/civilian','waiter')
        if key == "ladder":
            n = plan['metadata']['deck']
            state = 'ladder' + str(int(n < plan['metadata']['decks'])) + str(int(n > 1))
            put(x,y,'obj/structures/multiz',state)
        if key.startswith('control-'):
            put(x,y,'obj/machines/research_vr','server')
    return canvas, {k:((x-left+.5)*32,(top-y+.5)*32) for k,(x,y) in plan['anchors'].items()}


# Include the larger integration fixtures in their respective design groups.
FEATURED = {'yard-260-1', 'clinic-100-5', 'yard-100-4', 'listening-135-3'}


def paths(plan, marks, size):
    from collections import deque
    from audit_workplaces import near
    rooms = {(x,y) for y,row in plan['tile_rows'] for x,style,_,_,d in row
             if style not in ('glass','wall')}
    rooms -= {(x,y) for x,y,item,d,*extra in plan['fixtures']}
    rooms -= {tuple(point) for name,point in plan['anchors'].items() if name.startswith("control-")}
    points = {k:tuple(p) for k,p in plan['anchors'].items()}

    def walk(start, end, blocked):
        queue = deque([[start]])
        seen = {start}
        while queue:
            trail = queue.popleft()
            if trail[-1] == end:
                return trail
            for pos in near(*trail[-1]):
                if pos in rooms and pos not in seen and pos != blocked:
                    seen.add(pos)
                    queue.append(trail+[pos])
        raise ValueError('Unreachable route')

    a,b = points['entry'],points['objective']
    x0,y0 = marks['entry']
    lines = ''
    for key,color,offset,metric in [('shutter','#ffc356',-3,'ordinary'),('via','#41efdd',3,'detour')]:
        through=points[key]
        blocked=None if key=='shutter' else points['shutter']
        trail=walk(a,through,blocked)[:-1]+walk(through,b,blocked)
        assert len(trail)==plan['metadata'][metric]+1
        coords=' '.join(f'{x0+(x-a[0])*32+offset},{y0-(y-a[1])*32+offset}' for x,y in trail)
        lines+=f'<polyline points="{coords}" stroke="#091019" stroke-width="9"/><polyline points="{coords}" stroke="{color}" stroke-width="5"/>'
    return f'<svg viewBox="0 0 {size[0]} {size[1]}" fill="none" stroke-linejoin="round">{lines}</svg>'

rng=random.Random(83191)
names={'exchange':'Salvage exchange','rolling':'Rolling mill','theatre':'Operating theatre',
       'atrium':'Recovery atrium','array':'Antenna array','customs':'Customs archive','tow':'Tether field','shears':'The Shears','dock':'Pressure dock','garden':'Wintergarden',
       'triage':'Cliffside triage','orders':'Last Orders','relay':'Repair shop relay'}
if sys.argv[3:] == ['decks']:
    from PIL import ImageFont
    columns = [
        ('yard',3,'Rivet Works'), ('clinic',1,'Verdant Infirmary'), ('listening',3,'Night Watch'),
        ('yard',6,'Breakwater Exchange'), ('clinic',4,'Field Hospital'), ('listening',2,'Outer Array')]
    font = ImageFont.load_default(size=21)
    small = ImageFont.load_default(size=16)
    articles = []
    counters = {}
    maintenance = {}
    for kind, seed, name in columns:
        files = sorted(src.glob(f'{kind}-*-{seed}.json'))
        board = Image.new('RGB',(1500,610),'#08121c')
        draw = ImageDraw.Draw(board)
        draw.text((24,16), name.upper(), '#ecf4ff', font)
        draw.text((1470,19), 'E   Freight elevator      L   Escape ladder      +   Recovery', '#a3deeb', small,anchor='rt')
        tiles = []
        common = set()
        for path in files:
            deck = json.loads(path.read_text())
            bx,by = deck['anchors']['bulkhead']
            common.update((cell[0]-bx,y-by) for y,row in deck['tile_rows'] for cell in row)
        for index,path in enumerate(files):
            plan = json.loads(path.read_text())
            canvas, marks = render(plan, common)
            m = plan['metadata']
            assert m['decks']==len(files) and m['deck']==index+1
            stock = [id for row in plan['fixtures'] if len(row)>4 for id in row[4]]
            title = f"{index+1:02}   {names[m['site']]}"
            stats = f"{len(plan['fixtures'])} fixtures · {len(stock)} items · {len(set(stock))} types"
            file = path.stem+'.png'
            canvas.save(dest/file)
            bx, by = plan['anchors']['bulkhead']
            for room in m.get('service_rooms', []):
                if room in maintenance:
                    continue
                cells = [(x,y) for y,row in plan['tile_rows'] for x,style,r,owner,d in row if r == room]
                if not cells:
                    continue
                xvals,yvals = zip(*cells)
                cx = marks['bulkhead'][0]+16*(max(xvals)+min(xvals)-2*bx)
                cy = marks['bulkhead'][1]-16*(max(yvals)+min(yvals)-2*by)
                # Fixed scale keeps tiles aligned across every service-room view.
                view = Image.new('RGB',(416,416),'#07111a')
                view.paste(canvas, (208-round(cx),208-round(cy)))
                maintenance[room] = view
            service = m['service']
            if service not in counters:
                # Frame the public core including its lounge and service bays.
                cx,cy = ((u+v)/2 for u,v in zip(marks['bulkhead'],marks.get('inner',marks['outer'])))
                radius = 464
                counters[service] = canvas.crop((cx-radius,cy-radius,cx+radius,cy+radius)).resize((416,416),Image.Resampling.LANCZOS)
            width = board.width//len(files)
            x0 = width*index
            thumb = canvas.copy()
            thumb.thumbnail((width-28,464), Image.Resampling.LANCZOS)
            x,y = x0+(width-thumb.width)//2,55+(464-thumb.height)//2
            board.paste(thumb,(x,y))
            badges = ''
            for key,label,color in [('freight','E','#7be6f3'),('ladder','L','#edba6b'),('objective','+','#a2ed93')]:
                a,b = marks[key]
                u,v = a/canvas.width,b/canvas.height
                cx,cy = x+u*thumb.width,y+v*thumb.height
                draw.ellipse((cx-10,cy-10,cx+10,cy+10), color,'#08121c')
                draw.text((cx,cy),label,'#08121c',small,anchor='mm')
                badges += f'<b style="left:{100*u}%;top:{100*v}%;background:{color}">{label}</b>'
            draw.text((x0+24,532),title,'#f5ebd4',font)
            draw.text((x0+24,565),stats,'#93b3cc',small)
            tiles.append(f'<figure><h3>{title}</h3><small>{stats}</small><a href="{file}"><img src="{file}" alt="{title}">{badges}</a></figure>')
        board.save(dest/f'{kind}-{seed}.png')
        tabs = ''.join(f'<button data-index="{i}">Deck {i+1}</button>' for i in range(len(files)))
        articles.append(f'<h2>{name} <small>{kind} / seed {seed}</small></h2><nav><button data-index="-1" aria-pressed="true">Overview</button>{tabs}</nav><section>{"".join(tiles)}</section>')
    titles = dict(fuel="Propellant depot", canteen="Wayfarer canteen", clinic="Outpatient clinic",
                  power="Battery exchange", inn="Last Light Inn", foundry="Meridian materials exchange",
                  workshop="Orbital machine shop", armory="Frontier outfitter")
    shops = Image.new("RGB",(896,484*((len(counters)+1)//2)),"#08121c")
    labels = ImageDraw.Draw(shops)
    for n, service in enumerate(counters):
        title = titles[service]
        x,y = 16+(n%2)*448, 16+(n//2)*484
        labels.text((x,y),title,"#d7f3fb",font)
        shops.paste(counters[service],(x,y+36))
    shops.save(dest/'terminals.png')
    if maintenance:
        sheet = Image.new('RGB',(896,484*((len(maintenance)+1)//2)),'#08121c')
        labels = ImageDraw.Draw(sheet)
        for n,(title,picture) in enumerate(maintenance.items()):
            x,y = 16+(n%2)*448, 16+(n//2)*484
            labels.text((x,y),title,'#d7f3fb',font)
            sheet.paste(picture,(x,y+36))
        sheet.save(dest/'maintenance.png')
    (dest/'index.html').write_text("""<!doctype html><meta charset=utf-8><title>Expedition deck atlas</title>
<style>body{background:#08121c;color:#e1eeff;font:16px system-ui;margin:4%}h1{font-size:36px}h2{margin-top:50px;border-top:1px solid #3c5262;padding-top:22px}small,p{color:#a1bfd0;font-weight:400}h2 small{float:right;font-size:16px}section{display:flex;gap:12px}figure{margin:0;flex:1;min-width:0}h3{margin:8px 0}a{position:relative;display:block;margin-top:16px}img{width:100%;display:block}b{position:absolute;color:#08121c;transform:translate(-50%,-50%);width:22px;line-height:22px;border-radius:50%;text-align:center}input:not(:checked)~section b{display:none}@media(max-width:850px){section{display:block}}</style>
<h1>Expedition deck atlas</h1><p>Six native layouts with MapStudio sprites. Switch decks to compare the shaft positions. Select a map for full resolution. Each station shares one scale and origin across its decks. Counts cover work surfaces before mission rewards and crew spawn.</p>
"""+('<details><summary>Explore the maintenance rooms</summary><img style="max-width:896px" src="maintenance.png" alt="Service galleries and their work areas"></details>' if maintenance else '')+"""
<details><summary>See the staffed counters up close</summary><img style="max-width:896px" src="terminals.png" alt="Public terminals with physical merchandise"></details><br>
<input type=checkbox id=links checked><label for=links>Show markers &nbsp; E · Freight elevator &nbsp; L · Escape ladder &nbsp; + · Recovery</label>"""+''.join(articles)+"""
<style>
button{padding:9px 16px;margin:4px 6px 10px 0;color:#cef4fc;background:#142b3d;border:1px solid #42627a;border-radius:6px;cursor:pointer}
button[aria-pressed=true]{background:#81deed;color:#071626}section.stack{max-width:1050px;margin:auto}section.stack img{image-rendering:pixelated}
</style>
<script>
for(const nav of document.querySelectorAll('nav')){
  const panel=nav.nextElementSibling
  nav.addEventListener('click',event=>{
    const btn=event.target.closest('button')
    if(!btn)return
    const index=Number(btn.dataset.index)
    for(const option of nav.children)option.setAttribute('aria-pressed',String(option===btn))
    panel.classList.toggle('stack',index>=0)
    Array.from(panel.children).forEach((fig,i)=>fig.hidden=index>=0&&index!==i)
  })
}
</script>""",encoding='utf-8')
    sys.exit()
cards=[]
links=[]
for purpose in ('yard','clinic','listening'):
    for money in (300,260,190,135,100,70):
        files=sorted(src.glob(f'{purpose}-{money}-*.json'))
        rng.shuffle(files)
        files.sort(key=lambda p: p.stem not in FEATURED)
        seen=set()
        for path in files:
            plan=json.loads(path.read_text())
            m=plan['metadata']
            if m['site'] in seen:
                continue
            seen.add(m['site'])
            canvas,marks=render(plan)
            canvas.save(dest/(path.stem+'.png'))
            print(path.stem,m['site'],[s[0] for s in m['packages']])
            markers=''.join(f'<b style="left:{100*x/canvas.width}%;top:{100*y/canvas.height}%" title="{k}">{label}</b>' for k,label in [('entry','A'),('shutter','X'),('via','B'),('objective','C')] for x,y in [marks[k]])
            links.append(f'<a href="#{path.stem}">{names[m["site"]]} · {money}</a>')
            cards.append(f"""<article id="{path.stem}"><h2>{names[m['site']]} <small>{purpose} · {money} credits · seed {plan['seed']}</small></h2>
            <p>{plan['width']} × {plan['height']} field · {sum(len(row) for _,row in plan['tile_rows'])} mapped cells · {len(plan['fixtures'])} fixtures · {sum(len(v[4]) for v in plan['fixtures'] if len(v)>4)} supplies · {m['maintenance']} maintenance tiles · {m.get('service_loops',0)} hull walks</p><p>{' · '.join(m.get('service_rooms',[]))}</p><p>{' / '.join(k for k,_ in m['packages'])} · {m['cost']} spent · {m['incident']} gate · {m['ordinary']} steps through gate / {m['detour']} via bypass</p>
            <a href="{path.stem}.png">{paths(plan,marks,canvas.size)}{markers}<img src="{path.stem}.png" alt="{names[m['site']]}"></a></article>""")
            if len(seen)==2 or money==70 or purpose=='yard':
                break
(dest/'index.html').write_text("""<!doctype html><meta charset=utf-8><title>Expedition field sheets</title>
<style>body{background:#08111a;color:#e4ecf2;font:16px system-ui;margin:auto;width:94%;max-width:1100px}h1{font-size:36px}small,p{color:#a8c4d2;font:16px system-ui}article{border-top:1px solid #426071;padding:16px 0 42px}img{width:100%;display:block;image-rendering:pixelated}a{display:block;position:relative}b{display:none;position:absolute;color:#091824;background:#ffcd68;border-radius:50%;padding:2px 7px;transform:translate(-50%,-50%)}svg{display:none;position:absolute;inset:0;width:100%}input:checked~article b,input:checked~article svg{display:block}label{cursor:pointer}nav{display:flex;gap:8px;flex-wrap:wrap}nav a{padding:6px 10px;color:#bfe4ec;text-decoration:none;background:#183044;border-radius:5px}nav a:hover{background:#305072}article{margin-top:20px}p{line-height:1.5}h2{margin:0}small{float:right}</style>
<h1>Expedition field sheets</h1><p>Native plans with MapStudio textures and approximate department paint. Click a map for full resolution. Each station shares one scale and origin across its decks. Portable items are shown on their work surfaces. Utility equipment and simulated lighting are omitted.</p>
<input id="marks" type="checkbox"><label for="marks">Show routes from arrival A to destination C · <span style="color:#ffc356">gold via gate X</span> · <span style="color:#41efdd">teal via bypass B</span></label><br><br>
<nav>"""+''.join(links)+'</nav>'+''.join(cards),encoding='utf8')
