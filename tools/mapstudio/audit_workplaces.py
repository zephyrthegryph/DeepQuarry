"""Audit v2 station batches without depending on the generator's route implementation."""
import json
from collections import Counter, defaultdict
from pathlib import Path
import sys


def fingerprint(points):
    # Translation, rotation and reflection must not count as new silhouettes.
    transforms = []
    for _ in range(4):
        x0 = min(x for x,y in points)
        y0 = min(y for x,y in points)
        points = [(x-x0,y-y0) for x,y in points]
        xmax = max(x for x,y in points)
        transforms.extend((tuple(sorted(points)), tuple(sorted((xmax-x,y) for x,y in points))))
        points = [(-y,x) for x,y in points]
    return min(transforms)


def near(x,y):
    return ((x+1,y),(x-1,y),(x,y+1),(x,y-1))


def audit(plan):
    meta = plan['metadata']
    assert meta['cost']==meta['core']+sum(cost for _,cost in meta['packages'])
    assert meta['cost']<=meta['credits']
    grid = {(x,y):(k,r,d) for y,row in plan['tile_rows'] for x,k,r,o,d in row}
    assert len(grid)==sum(len(row) for y,row in plan['tile_rows'])
    floor = {p for p,(k,_,_) in grid.items() if k not in ('wall','glass')}
    props = {(x,y) for x,y,_,_,*extra in plan['fixtures']}
    assert len(props)==len(plan['fixtures']) and props<=floor
    pads={k[8:]:tuple(v) for k,v in plan['anchors'].items() if k.startswith("control-")}
    owners={(x,y):o for y,row in plan['tile_rows'] for x,k,r,o,d in row if k not in ('wall','glass','grate')}
    assert set(pads)==set(owners.values()), ('controls',set(owners.values())-set(pads))
    for owner,pos in pads.items():
        assert owners[pos]==owner and pos not in props and not grid[pos][2]
        props.add(pos)
    for x,y,item,d,*stock in plan['fixtures']:
        if stock:
            assert item in ('table','reinforced_table','shelf') and 1<=len(stock[0])<=2
    passage = {p for p,(_,room,_) in grid.items() if room in ('Link','Service','Bypass','Glazed walk','Tool return','Maintenance','Concourse')}
    # Seating alcoves belong to the concourse but do not widen the walking lane.
    passage -= {p for p in props if grid[p][1]=='Concourse'}
    for x,y in passage:
        assert not all((x+i,y+j) in passage for i in range(4) for j in range(4))
    for p in floor:
        k,r,d=grid[p]
        if k!='grate' and not d:
            assert all(t in grid and grid[t][0]!='grate' for t in near(*p)), ('leak',p)
    marks={k:tuple(p) for k,p in plan['anchors'].items()}
    assert grid[marks['shutter']][2] and grid[marks['outer']][2]
    offsets={1:(0,1),2:(0,-1),4:(1,0),8:(-1,0)}
    furniture={(x,y):item for x,y,item,_,*extra in plan['fixtures']}
    for (x,y),(_,_,d) in grid.items():
        if d:
            dx,dy=offsets[d]
            for t in [(x-dx,y-dy),(x+dx,y+dy)]:
                if (x,y)==marks['outer'] and t not in grid:
                    continue
                assert t in floor and t not in props, ('door',x,y,t)
    for x,y,item,d,*extra in plan['fixtures']:
        if item.endswith('_console') or item in ('crew_monitor','power_monitor'):
            dx,dy=offsets[d]
            t=x+dx,y+dy
            assert t in floor and t not in pads.values() and furniture.get(t,'') in ('','chair','visitor_bench','stool','executive_chair'), ('operator',x,y,item,t)
        if item in ('visitor_bench','chair','stool','executive_chair'):
            dx,dy=offsets[d]
            t=x+dx,y+dy
            target=furniture.get(t,'')
            assert t not in pads.values() and t in floor and (target=='table' or target.endswith('_console')
                                   or (item=='visitor_bench' and not target)), ('seat',x,y,t)
    queue=[marks['entry']]
    seen=set(queue)
    available=floor-props-{marks['shutter']}
    for p in queue:
        for t in near(*p):
            if t in available and t not in seen:
                seen.add(t)
                queue.append(t)
    assert available==seen and marks['objective'] in seen and marks['via'] in seen
    assert all(any(t in seen for t in near(*p)) for p in props)
    if 'service_hatch' in marks:
        def reaches(candidates):
            todo=[marks["entry"]]
            visited=set(todo)
            for point in todo:
                for other in near(*point):
                    if other in candidates and other not in visited:
                        visited.add(other)
                        todo.append(other)
            return marks["objective"] in visited
        gx,gy=marks["guard"]
        quiet={p for p in available if max(abs(gx-p[0]),abs(gy-p[1]))>3}
        assert reaches(quiet-{marks["register"],marks["worker"]}), "No quiet service route"
        assert not reaches({p for p in available if grid[p][1]!="Maintenance"}), "Uncontrolled bypass"
        assert reaches((available|{marks["shutter"]})-{p for p in available if grid[p][1]=="Maintenance"}), "No main route"
        assert grid[marks["inner"]][2] and marks["outer"] in near(*marks["entry"])
    if 'register' in marks:
        staff = {marks[k] for k in ('register','guard','worker')}
        assert len(staff)==3 and staff<=seen
        assert marks['register'] in near(*marks['customer'])
        assert {marks[f'display{i}'] for i in (1,2,3)} == {
            (x,y) for x,y,item,*_ in plan['fixtures'] if item=='sales_case'}
        # The counter and both shafts must be accessible without trespassing,
        # even with both constables and the attendant standing on their posts.
        public = available - staff - {marks['bulkhead']}
        route = [marks['entry']]
        visited = set(route)
        for p in route:
            for t in near(*p):
                if t in public and t not in visited:
                    visited.add(t)
                    route.append(t)
        assert {marks['customer'],marks['ladder'],marks['freight']} <= visited
    if meta.get('decks', 1) > 1:
        landings = {marks['freight'], marks['ladder']}
        assert len(landings) == 2 and landings <= seen
        assert not landings.intersection(pads.values())
        assert all(not grid[pos][2] for pos in landings)
    for row in plan['fixtures']:
        if len(row)>4:
            assert len(set(row[4])) == len(row[4]), ('duplicate stock',row)
    return fingerprint(grid),sum(bool(c[2]) for c in grid.values()),len(passage)


if __name__=='__main__':
    counts=defaultdict(Counter)
    stacks=defaultdict(dict)
    terminals={}
    for path in sorted(Path(sys.argv[1]).glob('*.json')):
        data=json.loads(path.read_text())
        try:
            shape,doors,hall=audit(data)
        except AssertionError:
            print('Replay',path)
            raise
        m=data['metadata']
        counts[m['purpose'],m['credits']][shape]+=1
        if m.get('decks', 1)>1:
            profile = int(path.stem.split('-')[-1])
            assert int(data['seed']) == (profile - 1 + 7919*(m['deck']-1)) % 16000000 + 1
            group = stacks[m['purpose'], profile, m['decks']]
            pads = data['anchors']
            bx,by = pads['bulkhead']
            alignment = [(pads[key][0]-bx,pads[key][1]-by) for key in ('ladder','freight','register','outer')]
            assert terminals.setdefault((m['purpose'],profile,m['decks']), alignment)==alignment, path
            assert m['deck'] not in group
            group[m['deck']] = m['site']
    for key, group in stacks.items():
        assert set(group)==set(range(1,key[2]+1)), ('incomplete stack',key)
        assert len(set(group.values()))==key[2], ('repeated principal',key)
    if stacks:
        print(len(stacks), 'complete stations')
    for key,c in counts.items():
        print(key,c.total(),'plans,',len(c),'distinct silhouettes')
