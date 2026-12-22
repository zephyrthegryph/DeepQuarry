"""Bake editable expedition DMM scenes into checked native input. No runtime path evaluation."""
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'tools/mapmerge2'))
from dmm import DMM

DEST = ROOT / 'verdigris/gen/layout/src/station_layout/workplaces.json'
SOURCE = ROOT / 'maps/expedition/workplaces'
TILES = ('steel', 'steel_dirty', 'white', 'steel_grid', 'steel_ridged', 'hydro', 'techmaint', 'dark')
FLOORS = {'/turf/simulated/floor/tiled/' + s: s for s in TILES}
FLOORS.update({'/turf/simulated/floor/' + s: s for s in ('wood','carpet','carpet/blue','bluegrid','grass','tiled/yellow','tiled/red','tiled/neutral')})
FLOORS.update({'/turf/simulated/floor/reinforced': 'reinforced',
               '/turf/simulated/wall': 'wall', '/turf/simulated/wall/glass': 'glass'})
registry = (ROOT / 'code/content/generated_station/generated_station_materializer.dm').read_text(encoding='utf8')
registry = registry.split('/proc/generated_station_rust_fixture_type(')[1].split('return null')[0]
fixtures = {atom: re.findall(r'"([^"]+)"', names)[0]
            for names, atom in re.findall(r'if\((.+)\) return (/\S+)', registry)}
fixtures['/obj/structure/table/standard'] = 'table'
fixtures['/obj/machinery/door/airlock'] = 'door'


def bake(path):
    scene = DMM.from_file(path)
    points = json.loads(path.with_suffix('.json').read_text())
    cells = []
    if scene.size.z != 1 or len(scene.grid) != scene.size.x * scene.size.y:
        raise ValueError(path)
    for coord in sorted(scene.grid):
        *objects, turf, area = scene.get_tile(coord)
        if turf == '/turf/space' and not objects and area == '/area/space':
            continue
        group = re.fullmatch(r'/area/generated_station(?:\{name = "([^"]+)"\})?', area)
        if not group or len(objects) > 1:
            raise ValueError((path, coord))
        kind, item, facing = FLOORS.get(turf), '', 2
        if turf == '/turf/space' and objects == ['/obj/structure/lattice']:
            kind = 'grate'
        elif objects:
            obj = re.fullmatch(r'([^{}]+)(?:\{dir = ([1248])\})?', objects[0])
            if not obj or obj[1] not in fixtures or kind in ('glass', 'wall'):
                raise ValueError((path, coord, objects))
            item, facing = fixtures[obj[1]], int(obj[2] or 2)
        if not kind:
            raise ValueError((path, coord, turf))
        cells.append([[coord[0], coord[1]], [kind, group[1] or '', item, facing]])
    grid = {tuple(pos): tile for pos, tile in cells}
    required = {'entry','outer'}
    if path.stem.islower():
        required.update(('shutter','via','objective'))
    if set(points) != required or any(tuple(p) not in grid for p in points.values()):
        raise ValueError((path, points))
    if grid[tuple(points['outer'])][0] != 'wall' or grid[tuple(points['entry'])][2]:
        raise ValueError(path)
    offsets = {1:(0,1), 2:(0,-1), 4:(1,0), 8:(-1,0)}
    for (x,y), (_,_,item,d) in grid.items():
        dx,dy = offsets[d]
        if item == 'door':
            for sign in (-1,1):
                side = grid.get((x+dx*sign, y+dy*sign))
                if not side or side[0] in ('wall','glass') or side[2] not in ('','door'):
                    raise ValueError((path, x, y, 'door approach', side))
        if item in ('visitor_bench','chair','stool','executive_chair'):
            front = grid.get((x+dx, y+dy))
            if not front or front[0] in ('wall','glass','grate') or not (
                    front[2] == 'table' or front[2].endswith('_console')
                    or (item == 'visitor_bench' and not front[2])):
                raise ValueError((path,x,y,'seat faces',front))
    return dict(points=points, cells=cells)


if __name__ == '__main__':
    payload = json.dumps({p.stem: bake(p) for p in sorted(SOURCE.glob('*.dmm'))},
                         sort_keys=True, separators=(',', ':')) + '\n'
    if '--check' in sys.argv:
        if DEST.read_text() != payload:
            sys.exit('Rebake with python tools/build/workplaces.py')
    else:
        DEST.write_text(payload, newline='\n')
