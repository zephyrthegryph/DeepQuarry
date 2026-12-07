#!/usr/bin/env python3
"""Deterministic, re-runnable rename: DeepQuarry / dq_ / CHOMP -> FluffStation / Fluff.

    python3 tools/rename/fluffstation.py --report     # analyse only: map, collisions, residue (writes nothing)
    python3 tools/rename/fluffstation.py --apply      # edit file contents, git mv the files, regenerate nothing else
    python3 tools/rename/fluffstation.py --apply --force   # apply although collisions are unresolved (never use for landing)

Run it from the root of a worktree (anywhere inside it works). It is idempotent: on a tree that is already renamed it
finds nothing to do, and on fresh master it renames what landed meanwhile. Decisions live in the tables below:

  * PROJECT_RULES / CHOMP rules   the project-name words (DeepQuarry, Deep Quarry, CHOMPStation, Chomp ...)
  * the dq prefix is DROPPED      `dq_x` -> `x`, `DQ_X` -> `X`, `DqX` -> `X`, `dqx` -> `x`, `a-dq-b` -> `a-b`
  * OVERRIDES                     the descriptive name chosen where dropping the prefix collides (or is too generic);
                                  keyed by the OLD token, applied everywhere that token occurs
  * PROTECTED / EXCLUDED          external names and history that must not change (see the lists)

Collision rules (a collision is detected, never silently resolved):
  - a renamed token may not equal an existing identifier of the same family (dm code outside strings/comments,
    tgui, tools, verdigris); a DM type path may not land on an existing path; two old tokens may not merge;
  - a renamed file path may not land on an existing or another renamed path;
  - a DM builtin / keyword, an empty name or a name starting with a digit is a collision;
  - an environment variable (a DQ_ token used in tools/) may not become a generic name (GENERIC_ENV).
"""
import argparse
import collections
import os
import re
import subprocess
import sys

# --------------------------------------------------------------------------------------------------------------
# Decisions
# --------------------------------------------------------------------------------------------------------------

# History and measurement evidence that is not edited (paths, the commit history and old receipts stay as written).
EXCLUDED_PREFIXES = (
    'html/changelogs/archive/',
    'tools/dmb/bench/receipts/',
    'tools/dmb/phase0/',
    'tools/dmb/archive/',
    # A pinned BYOND image compiled from this source (receipt.json source_sha256); its test reads the dq_ proc names.
    'tools/dmb/fixtures/phase1/intrinsic_initializer_mutability/',
    'tools/dmb/crates/dmbc/src/intrinsic_initializer_facts.rs',
    'tools/dm-health/',          # off-limits tree
    'tools/rename/',             # this script
    'LICENSE', 'COPYING', 'ATTRIBUTIONS.md',
)
# Files whose content holds the one deliberate legacy name (a read-only migration of the old cache root).
LEGACY_SHIM_FILES = ('tools/lib/legacy_cache.sh',)

# External or deliberately kept names: swapped for a placeholder before any rule runs, restored at the end.
PROTECTED = [
    'dq-wt',                          # the worktree root E:/projects/dq-wt (holds the live pool and the test server)
    'CHOMPStation2',                  # the GitHub repo, the user's folder E:/projects/CHOMPStation2, the upstream name
    'chompstation13',                 # wiki.chompstation13.net / manifest.chompstation13.net
    'github-deepquarry',              # the ssh host alias of the git remote
    'zephyrthegryph/DeepQuarry',      # the GitHub repo
]

# Lines that credit the upstream stay as written for the CHOMP rule.
ATTRIBUTION_LINE = re.compile(
    r'(?i)(ported?\s+from|port\s+of|upstream\s+port|originally|original\s+\w+\s+code|lineage|forked?\s+from|credit|authored\s+by|'
    r'hard-forked|derived\s+from)')

# English verbs that merely start with the word chomp.
CHOMP_WORD_KEEP = ('chomped', 'chomps', 'chomping', 'chomper', 'chompers', 'chompy', 'Chompers')

# Where dropping the prefix collides or is too generic, the chosen name (old token -> new token). Filled from --report.
OVERRIDES = {
    # --- DM: dropping the prefix would land on an existing definition (type var/proc, global proc, type path) ---
    'dq_active_category': 'open_category', 'dq_actor_can_act': 'actor_may_act', 'dq_armor': 'make_armor',
    'dq_burn': 'burn_tracker', 'dq_burn_state': 'burn_tracker_state', 'dq_cache_key': 'catalog_cache_key',
    # a global proc named set_<x> would shadow the setter the build generates for a state field or var <x>: assign_<x> instead
    'dq_set_belly_cycles': 'assign_belly_cycles', 'dq_set_blood_color': 'assign_blood_color', 'dq_set_catalogue_delay': 'assign_catalogue_delay',
    'dq_set_chat_color_cache': 'assign_chat_color_cache', 'dq_set_cloaked': 'assign_cloaked', 'dq_set_cloaked_selfimage': 'assign_cloaked_selfimage',
    'dq_set_fluorescent': 'assign_fluorescent', 'dq_set_forensic_data': 'assign_forensic_data', 'dq_set_hovering': 'assign_hovering',
    'dq_set_moved_recently': 'assign_moved_recently', 'dq_set_parachute': 'assign_parachute', 'dq_set_was_bloodied': 'assign_was_bloodied',
    # the accessors the build generates from a lazy slot's name (<slot>_of, _peek, _clear) follow the renamed slot
    'dq_burn_of': 'burn_tracker_of', 'dq_burn_clear': 'burn_tracker_clear', 'dq_tab_of': 'tab_slot_of', 'dq_tab_peek': 'tab_slot_peek',
    'dq_vitals_clear': 'vitals_slot_clear',
    'dq_glow_of': 'glow_level_of', 'dq_glow_alpha': 'glow_level_alpha',
    'dq_count_of': 'count_entries_of', 'dq_faction_data': 'faction_data_row', 'dq_fixture': 'fixture_reagents',
    'dq_flag': 'flag_seen', 'set_dq_flag': 'set_flag_seen', 'dq_get_cloaked_selfimage': 'cloaked_selfimage_of',
    'dq_get_material': 'material_of_part', 'dq_has_tag': 'datum_has_tag', 'dq_holder': 'holder_structure',
    'dq_hop_crate': 'hop_test_crate', 'dq_host': 'host_window', 'dq_impact_response': 'impact_response_for',
    'dq_init_plan_types': 'init_plan_type_list', 'dq_is_ready': 'pred_is_ready', 'dq_keyed': 'keyed_button',
    'dq_ledger': 'ledger_probe', 'dq_lives_for': 'brief_effect', 'dq_long': 'long_stage', 'dq_make_wall': 'build_test_wall',
    'dq_near': 'within_epsilon', 'dq_notify_damage': 'notify_mob_damage', 'dq_overlay': 'belly_overlay_ref',
    'dq_probe': 'probe_vote', 'dq_property': 'property_of', 'dq_proto': 'proto_of', 'dq_report_caught': 'report_caught_exception',
    'dq_req': 'req_refusal', 'dq_rules': 'rule_table', 'dq_settle': 'settle_ticks', 'dq_tab': 'tab_slot', 'dq_test': 'test_key',
    'dq_use': 'use_item_on', 'dq_values': 'current_values', 'dq_variant_table': 'variant_table_for', 'dq_vitals': 'vitals_slot', 'dq_vitals_state': 'vitals_slot_state', 'dq_tab_state': 'tab_slot_state',
    'dqai_log': 'ai_trace_log', 'dq_categories': 'pref_categories',
    # --- files and tools whose stripped name already exists ---
    '_preference_dq': '_preference_api', 'dq_construction_tests': 'construction_unit_tests',
    'dq_interaction_tests': 'interaction_unit_tests', 'dq_inventory_tests': 'inventory_unit_tests',
    'dq_lifecycle_tests': 'lifecycle_unit_tests', 'dq_ownership_tests': 'ownership_unit_tests',
    'dq_analyze': 'analyze_core', 'dq_below_normal': 'run_below_normal', 'dq_cargo_target': 'cargo_target_dir',
    'dq_detach': 'detach_process', 'dq_focus': 'test_focus', 'dq_foo': 'foo_fixture', 'dq_icons': 'icon_repack',
    'dq_lock': 'lockfile', 'dq_lock_drop': 'drop_lockfile', 'dq_lock_take': 'take_lockfile', 'dq_owner_fields': 'owner_field_list',
    'dq_pin': 'pin_check', 'dq_proc_start': 'proc_start_marker', 'dq_type_var': 'type_var_lookup', 'dqp': 'pprobe',
    'modular_dq': 'modular_pack', '_dq_n': '_git_cfg_n', '_dq_k': '_git_cfg_k',
    'DQEdit': 'FluffStationEdit', 'DQAdd': 'FluffAdd',
    # --- tgui kit components (the stripped names are tgui core components) ---
    'DqTabs': 'KitTabs', 'DqListRow': 'KitListRow', 'DqListRows': 'KitListRows', 'DqTitleBar': 'KitTitleBar',
    'DqTitleBar__title': 'KitTitleBar__title', 'DqCloseButton': 'KitCloseButton',
    # --- environment variables that would be generic or collide ---
    'DQ_PRIORITY': 'BUILD_PRIORITY', 'DQ_BUILD_ROOT': 'CHECKOUT_BUILD_ROOT', 'DQ_BUILD_ROOT_FROM_GIT': 'CHECKOUT_BUILD_ROOT_FROM_GIT',
    'DQ_COMPILER': 'DM_COMPILER', 'DQ_COMPILER_STRICT': 'DM_COMPILER_STRICT', 'DQ_COMPILER_FALLBACK': 'DM_COMPILER_FALLBACK',
    'DQ_CACHE_ROOT': 'TOOLS_CACHE_ROOT', 'DQ_BASH': 'BASH_EXE', 'DQ_DEFINES': 'FOCUSED_TEST_DEFINES', 'DQ_DREAMCHECKER': 'DREAMCHECKER_ENABLE',
    'DQ_PREWARM': 'ANALYZE_PREWARM', 'DQ_SLOTS': 'MACHINE_SLOTS', 'DQ_STALENESS': 'TEST_STALENESS',
    'DQ_STALENESS_FULL_EVERY': 'TEST_STALENESS_FULL_EVERY', 'DQ_CONTRACT': 'PROBE_CONTRACT', 'DQ_RETIRE': 'PROBE_RETIRE',
    'DQ_X': 'SAMPLE_X', 'DQ_Y': 'SAMPLE_Y', 'DQ_ANALYZE_PROFILE': 'ANALYZE_BUILD_PROFILE',
    'DQ_CARGO_INCREMENTAL': 'CARGO_INCREMENTAL_MODE', 'DQ_CPU_ACCOUNT': 'CPU_ACCOUNTING', 'DQ_DMBC_EXE': 'DMBC_EXE_PATH',
    'DQ_ENGINE_HASH': 'ENGINE_HASH_OVERRIDE', 'DQ_LANE_CLASS': 'LANE_POOL_CLASS', 'DQ_LEASE_DIR': 'LANE_LEASE_DIR',
    'DQ_SLOTS_DIR': 'MACHINE_SLOTS_DIR', 'DQ_TEXT_PROBE': 'TREE_TEXT_PROBE', 'DQ_VERDIGRIS_PROVENANCE': 'VERDIGRIS_PROVENANCE_MODE',
    'DQ_WIP_TREE': 'WIP_TREE_OK', 'DQ_WORLD_REGISTRY': 'FOCUSED_WORLD_REGISTRY', 'DQ_WT_ROOT': 'WORKTREE_ROOT',
}
KEBAB_OVERRIDES = {'non-DQ': 'non-FluffStation', 'DQ-specific': 'FluffStation-specific'}
# Reviewed: the stripped name exists only as an unrelated local in another script or scope, so nothing merges.
ACCEPTED = {'dq_land', 'dq_worktree', 'dq_settle_noop'}

# Environment variable names that would be too generic once the prefix is dropped (the user's examples first).
GENERIC_ENV = {
    'PRIORITY', 'COMPILER', 'BUILD_ROOT', 'BASH', 'ROOT', 'DIR', 'HOME', 'PATH', 'CACHE', 'CACHE_ROOT', 'TARGET', 'MODE',
    'DEBUG', 'VERBOSE', 'TRACE', 'PROFILE', 'THREADS', 'WORKERS', 'TIMEOUT', 'STORE', 'KEEP', 'FORCE', 'SEED', 'DEFINES',
    'DREAMCHECKER', 'SLOTS', 'USER', 'SHELL', 'TEMP', 'TMP', 'PORT', 'HOST', 'CI', 'LANE', 'RUN', 'TEST', 'TESTS',
}

DM_KEYWORDS = set('''
as break continue del do else for global goto if in new null return set sleep spawn switch tmp var verb proc while static
const step_x step_y list text num icon sound file client mob obj turf area atom datum world usr src args type name desc
tag ref layer plane pixel_x pixel_y density opacity loc dir contents vars parent_type gender x y z alpha color
animate arccos arcsin arctan alert abs ascii2text block bounds call ckey cmptext copytext cos findtext get_dist get_step
hearers image input length locate lowertext max min oview range rand replacetext round sin sqrt text2num view walk
'''.split())

# Contexts for the bare word dq (no underscore): path segments of the tgui shared kit.
KIT_NAME = 'kit'
# A unit-test fixture type (an atom subtype defined under code/tests) carried `dq_` in its path, and three sweeps skip such types by
# looking for it. Dropping the prefix would turn the fixtures into candidates for the sweeps, so a fixture type token keeps a marker.
FIXTURE_ROOTS = ('obj', 'mob', 'turf', 'area')
FIXTURE_MARK = 'fixture_'
FIXTURE_UNDO = {'fixture_medical_reference': 'medical_reference', 'fixture_test_server': 'test_server',
                # the state type of a lazy slot is named after the slot var (<var>_state): vitals_slot, tab_slot
                'vitals_state': 'vitals_slot_state', 'tab_state': 'tab_slot_state'}
OLD_CACHE_NAMES = ('dq-cache',)

# --------------------------------------------------------------------------------------------------------------

ROOT = subprocess.check_output(['git', 'rev-parse', '--show-toplevel'], text=True).strip()
os.chdir(ROOT)

PH_OPEN, PH_CLOSE = '\ue000', '\ue001'


def sh(*args):
    return subprocess.check_output(args, cwd=ROOT).decode('utf8', 'surrogateescape')


def tracked_files():
    out = sh('git', 'ls-files', '-z')
    return [f for f in out.split('\0') if f]


def excluded(path):
    return path.startswith(EXCLUDED_PREFIXES)


def family(path):
    top = path.split('/', 1)[0]
    if top in ('code', 'maps', 'interface'):
        return 'dm'
    if top == 'tgui':
        return 'web'
    if top == 'verdigris':
        return 'rs'
    if top in ('tools', 'bin', '.github') or '/' not in path:
        return 'tools'
    return 'doc'


def read_text(path):
    try:
        with open(path, 'rb') as fh:
            data = fh.read()
    except OSError:
        return None
    if b'\0' in data[:8192]:
        return None
    return data.decode('utf8', 'surrogateescape')


CODE_EXT = ('.dm', '.ts', '.tsx', '.js', '.scss', '.css', '.md', '.rs', '.py', '.sh', '.ps1', '.cmd', '.yml', '.yaml', '.toml', '.html', '.dme', '.cfg')


# ---- token model ----------------------------------------------------------------------------------------------

TOKEN = re.compile(r'[A-Za-z0-9_]+')
KEBAB = re.compile(r'[A-Za-z0-9_]+(?:-[A-Za-z0-9_]+)+')


def default_new(tok, glued=True):
    """The new spelling of an underscore token whose dq prefix/segment is dropped, or None if it is not a dq token.
    glued=False limits it to the clean `_dq_` segment form (data files such as .json/.dmm carry base64 and map keys)."""
    if tok in ('dq', 'DQ', 'Dq', 'dq_', 'DQ_') or '_' not in tok and not re.match(r'^(Dq|DQ|dq)', tok):
        return None
    parts = tok.split('_')
    kept = [p for p in parts if p not in ('dq', 'DQ')]
    if len(kept) != len(parts):
        return '_'.join(kept)
    if not glued:
        return None
    m = re.match(r'^(?:Dq|DQ)([A-Z][a-z][A-Za-z0-9_]*)$', tok)          # DqTabs, DQAdd, DQCharacterSetup
    if m:
        return m.group(1)
    m = re.match(r'^DQ([A-Z][A-Z0-9_]+)$', tok)                         # DQAI_RESULT
    if m:
        return m.group(1)
    m = re.match(r'^dq([a-z][a-z0-9_]*)$', tok)                         # dqpin_server, dqai_log
    if m:
        return m.group(1)
    return None


def kebab_new(tok):
    """A hyphenated token with a hyphen-delimited dq component (dq-cache is a project rule, not this)."""
    comps = tok.split('-')
    if not any(c in ('dq', 'DQ', 'Dq') for c in comps):
        return None
    kept = [c for c in comps if c not in ('dq', 'DQ', 'Dq')]
    return '-'.join(kept)


DM_COMMENT_STRING = re.compile(r'//[^\n]*|/\*.*?\*/|"(?:[^"\\\n]|\\.)*"|\'(?:[^\'\\\n]|\\.)*\'', re.S)
DM_PATH = re.compile(r'(?<![A-Za-z0-9_)\]"\'])((?:/[A-Za-z_][A-Za-z0-9_]*)+)')
IDENT = re.compile(r'[A-Za-z_][A-Za-z0-9_]*')


DM_DEF_VAR = re.compile(r'^(\t*)[^\n]*?\bvar(?:/[A-Za-z_][A-Za-z0-9_]*)*/([A-Za-z_][A-Za-z0-9_]*)', re.M)
DM_DEF_PROC = re.compile(r'^(\t*)[^\n]*?/(?:proc|verb)/([A-Za-z_][A-Za-z0-9_]*)', re.M)
DM_DEF_DEFINE = re.compile(r'^\s*#\s*define\s+([A-Za-z_][A-Za-z0-9_]*)', re.M)
DM_DEF_GLOBAL = re.compile(r'\bGLOBAL_[A-Z_]+\(\s*([A-Za-z_][A-Za-z0-9_]*)')
DM_DEF_BLOCKPROC = re.compile(r'^\t([A-Za-z_][A-Za-z0-9_]*)\([^;\n]*\)[ \t]*$', re.M)
DM_DEF_DECL = re.compile(r'\b(?:TRACKED|SCHEMA|SETTER|STAT|SYSTEM_DEF|ACTION|ADMIN_VERB|STATIC_ENTRY)\(\s*(?:[A-Za-z_/][A-Za-z0-9_/]*\s*,\s*)?([A-Za-z_][A-Za-z0-9_]*)')
BLANK = re.compile(r'[^\n]')


def dm_code_idents(text):
    """Names DEFINED at type or global level in DM code (var/proc/verb/#define/GLOBAL_*/declaration macros/block procs), outside
    comments and strings. Locals (a var or call inside a proc body) are scoped and do not count. A new name may not equal one of
    these: a second definition would merge or override."""
    code = DM_COMMENT_STRING.sub(lambda m: BLANK.sub(' ', m.group(0)), text)
    names = set(DM_DEF_DEFINE.findall(code)) | set(DM_DEF_GLOBAL.findall(code)) | set(DM_DEF_DECL.findall(code))
    lines = code.split('\n')
    header_is_proc = False
    for ln in lines:
        if ln.startswith('/'):
            header_is_proc = '(' in ln.split('=')[0]
            m = DM_DEF_PROC.match(ln)
            if m:
                names.add(m.group(2))
            m = re.match(r'^/[^\n]*?\bvar(?:/[A-Za-z_][A-Za-z0-9_]*)*/([A-Za-z_][A-Za-z0-9_]*)', ln)
            if m:
                names.add(m.group(1))
            m = re.match(r'^/[^\n(]*?/([A-Za-z_][A-Za-z0-9_]*)\(', ln)
            if m:
                names.add(m.group(1))
            continue
        if header_is_proc or not ln.startswith('\t') or ln.startswith('\t\t'):
            continue
        m = re.match(r'^\t(?:var|proc|verb)(?:/[A-Za-z_][A-Za-z0-9_]*)*/([A-Za-z_][A-Za-z0-9_]*)', ln)
        if m:
            names.add(m.group(1))
            continue
        m = DM_DEF_BLOCKPROC.match(ln)
        if m:
            names.add(m.group(1))
    return names


GEN_DEF = [
    re.compile(r'\b(?:def|class|function|const|let|var|fn|struct|enum|mod|trait|type|interface|static|local|export|readonly|declare|use)\s+(?:async\s+|mut\s+|function\s+|const\s+|default\s+)*([A-Za-z_][A-Za-z0-9_]*)'),
    re.compile(r'^\s*(?:function\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*\(\)\s*\{', re.M),
    re.compile(r'^\s*(?:export\s+)?([A-Za-z_][A-Za-z0-9_]*)=', re.M),
    re.compile(r'\$\{?([A-Z_][A-Z0-9_]*)'),
    re.compile(r'process\.env\.([A-Za-z_][A-Za-z0-9_]*)'),
    re.compile(r'env::var(?:_os)?\(\s*"([A-Za-z_][A-Za-z0-9_]*)"'),
    re.compile(r'\bas\s+([A-Za-z_][A-Za-z0-9_]*)'),
    re.compile(r'^\s*(?:export\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*=\s*', re.M),
    re.compile(r'^\[?\s*name\s*=\s*"([A-Za-z0-9_-]+)"', re.M),
]


def generic_defs(text):
    names = set()
    for rx in GEN_DEF:
        names.update(rx.findall(text))
    return names


def dm_paths(text):
    return DM_PATH.findall(text)


# ---- project rules ---------------------------------------------------------------------------------------------

def protect(text, store):
    for lit in PROTECTED:
        if lit in text:
            idx = len(store)
            store.append(lit)
            text = text.replace(lit, PH_OPEN + str(idx) + PH_CLOSE)
    return text


def restore(text, store):
    if PH_OPEN not in text:
        return text
    return re.sub(PH_OPEN + r'(\d+)' + PH_CLOSE, lambda m: store[int(m.group(1))], text)


PROJECT_PAIRS = [
    ('DEEPQUARRY', 'FLUFFSTATION'), ('DeepQuarry', 'FluffStation'), ('Deepquarry', 'FluffStation'),
    ('Deep Quarry', 'FluffStation'), ('Deep quarry', 'FluffStation'), ('deepquarry', 'fluffstation'),
    ('deep_quarry', 'fluffstation'), ('DEEP_QUARRY', 'FLUFFSTATION'),
]
RE_PROJECT = re.compile('|'.join(re.escape(a) for a, _ in sorted(PROJECT_PAIRS, key=lambda p: -len(p[0]))))
PROJECT_MAP = dict(PROJECT_PAIRS)

CHOMP_STATION = re.compile(r'(?i)chompstation(?!2)')
CHOMP_WORD = re.compile(r'(?<![A-Za-z])(CHOMP|Chomp|chomp)(?![a-z]|Station)|(?<=[a-z])Chomp(?![a-z])')
CHOMP_VERB_LINE = re.compile(r'(?i)\bchomp (?:through|on|down|at)\b')
CHOMP_KEEP_PREFIX = re.compile(r'(?<![A-Za-z])(?:chomped|chomps|chomping|chomper|chompers|chompy|Chompers)')


def chomp_station_repl(m):
    s = m.group(0)
    if s.isupper():
        return 'FLUFFSTATION'
    if s == s.lower():
        return 'fluffstation'
    return 'FluffStation'


def chomp_word_repl(m):
    s = m.group(0)
    if s == 'CHOMP':
        return 'FLUFF'
    if s == 'chomp':
        return 'fluff'
    return 'Fluff'


def chomp_rules(text):
    if 'omp' not in text and 'OMP' not in text:
        return text
    out = []
    for line in text.splitlines(keepends=True):
        if ('homp' in line or 'HOMP' in line) and not ATTRIBUTION_LINE.search(line) and not CHOMP_VERB_LINE.search(line):
            line = CHOMP_STATION.sub(chomp_station_repl, line)
            line = CHOMP_WORD.sub(chomp_word_repl, line)
        out.append(line)
    return ''.join(out)


RE_CONTRACT_ID = re.compile(r'DQ-(?=\d|\[|CE-|SUB-|EV-|CAND-)')
RE_DQ_PROSE = re.compile(r'(?<![A-Za-z0-9_|:?-])DQ(?![A-Za-z0-9_|)*-])')
RE_DQ_TITLE = re.compile(r'(?<![A-Za-z0-9_])Dq (?=[A-Z])')
RE_DQ_DOT = re.compile(r'(?<![A-Za-z0-9_-])dq\.(?=[a-z])')
RE_CACHE_SEG = re.compile(r"(\.cache(?:['\"]\s*,\s*|\"\)\.join\())(['\"])dq\2")
RE_DQ_PATHSEG = re.compile(r'(?<=/)dq(?=[/\'"`\s)\]:;,.]|$)')
RE_DQ_SLASH = re.compile(r'(?<![A-Za-z0-9_-])dq(?=/[A-Za-z])')


def proj_text(text, path_mode=False):
    text = RE_PROJECT.sub(lambda m: PROJECT_MAP[m.group(0)], text)
    if path_mode:
        return CHOMP_WORD.sub(chomp_word_repl, CHOMP_STATION.sub(chomp_station_repl, text))
    return chomp_rules(text)


def proj_new(tok):
    """A token after the project-name rules alone (used to check collisions of the final name)."""
    if not any(w in tok for w in ('eepquarry', 'EEPQUARRY', 'eep_quarry', 'homp', 'HOMP')):
        return tok
    return proj_text(tok, path_mode=True)


def make_transform(token_map, kebab_map, is_dmm=False):
    def tok_sub(m):
        t = m.group(0)
        if is_dmm and '_' not in t:
            return t                                     # a bare word in a map is a key code, never a name
        return token_map.get(t, t)

    def kebab_sub(m):
        t = m.group(0)
        return kebab_map.get(t, t)

    def transform(text, path_mode=False):
        if path_mode and text == 'dq':
            return KIT_NAME                              # a directory of the tgui shared kit
        store = []
        text = protect(text, store)
        for old in OLD_CACHE_NAMES:
            text = text.replace(old, 'fluff-cache')
        text = text.replace('.cache/dq', '.cache/fluff')
        text = RE_CACHE_SEG.sub(lambda m: m.group(1) + m.group(2) + 'fluff' + m.group(2), text)
        if 'dq' in text or 'DQ' in text or 'Dq' in text:
            if not is_dmm:
                text = RE_CONTRACT_ID.sub('FS-', text)
                text = RE_DQ_TITLE.sub('', text)
                text = RE_DQ_DOT.sub('', text)
                text = RE_DQ_PATHSEG.sub(KIT_NAME, text)
                text = RE_DQ_SLASH.sub(KIT_NAME, text)
                text = RE_DQ_PROSE.sub('FluffStation', text)
            text = KEBAB.sub(kebab_sub, text)
        text = TOKEN.sub(tok_sub, text)
        text = proj_text(text, path_mode)
        return restore(text, store)

    return transform


# --------------------------------------------------------------------------------------------------------------

SHIM_TEXT = """#!/usr/bin/env bash
# Leases taken before the cache root was renamed (the old root E:/dq-cache) must stay releasable. This file is the one place the old
# root's name survives, on purpose: it is read, never written or deleted (the user removes the old folder by hand). The lane pool
# sources it right after it names its state directory; the first run copies the old leases over, later runs find the stamp and do nothing.
LEGACY_CACHE_ROOT="${LEGACY_CACHE_ROOT:-E:/dq-cache}"
legacy_cache_migrate_leases() { # <new lane-pool state dir>
	local new="$1" old="$LEGACY_CACHE_ROOT/lane-pool" f
	[ -d "$old" ] || return 0
	[ -f "$new/.legacy-migrated" ] && return 0
	mkdir -p "$new" 2>/dev/null || return 0
	for f in "$old"/*.lease; do
		[ -f "$f" ] || continue
		[ -e "$new/${f##*/}" ] || cp -p "$f" "$new/${f##*/}"
	done
	: >"$new/.legacy-migrated"
	echo "lane_pool: copied the leases of the old cache root ($old) into $new" >&2
}
"""


ENV_REGISTRY_SNIPPET = (
    "\n\ndef _env_pattern() -> str:\n"
    '    """The environment variable names of the tooling: tools/ci/env_names.txt (one per line) plus every DMB_ knob. A new variable\n'
    '    is added to that file; the names carry no common prefix, so the file is what tells them from a script\'s own variables."""\n'
    "    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'env_names.txt')\n"
    "    with open(path, encoding='utf-8') as fh:\n"
    "        names = sorted({ln.strip() for ln in fh if ln.strip() and not ln.startswith('#')}, key=len, reverse=True)\n"
    "    return '(?:' + '|'.join(re.escape(n) for n in names) + r'|DMB_[A-Z0-9_]*[A-Z0-9])'\n\n\n"
    "ENV = _env_pattern()\n"
)


# Text edits that are not renames: places where the dq prefix was itself the logic. `old` is the text as it stands after the rename
# (so it only contains what the rename leaves alone); each must match exactly once, else the run fails loudly.
ENV_NAMES_FILE = 'tools/ci/env_names.txt'
PATCHES = [
    ('tools/analyze/src/lints/silent_catch.rs', r'\b(?:dq_)?report_caught\s*\(', r'\b(?:report_caught_exception|report_caught)\s*\(',
     'the dq_ report_caught helper became report_caught_exception; the plain report_caught of the scheduler stays accepted'),
    ('tools/ci/check_ratchets.sh', r"'^tools/(dq_[a-z_]+\.sh|lib/|ci/)'", r"'^tools/([a-z_]+\.sh|lib/|ci/)'",
     'the tool scripts lost their dq_ prefix'),
    ('tools/dmb/fixtures/native/incremental_runtime_contract/run.py', r'r"DQ_[A-Z_]+"', r'r"[A-Z][A-Z_]+"',
     'the probe log prefixes lost their DQ_ prefix'),
    ('code/tests/unit_tests/dq_fresh_look_default.dm', '!findtext("[type]", "/dq_")', '!findtext("[type]", "/fixture_")',
     'unit-test fixture types are recognised by their fixture_ marker'),
    ('code/tests/unit_tests/dq_fresh_look_default.dm', '// dq_ types are unit-test fixtures', '// fixture_ types are unit-test fixtures', 'comment'),
    ('code/tests/unit_tests/dq_loot_behaviour.dm', 'findtext("[type]", "/dq_")', 'findtext("[type]", "/fixture_")', 'fixture marker'),
    ('code/tests/unit_tests/dq_refs_teardown_property.dm', '!findtext("[path]", "/dq_")', '!findtext("[path]", "/fixture_")', 'fixture marker'),
    ('tools/ci/test_land.sh', "grep -E '^(DQ_|GIT_CONFIG_)'", 'grep -E "^GIT_CONFIG_|^($(paste -sd\'|\' "$(dirname "${BASH_SOURCE[0]}")/env_names.txt"))\\$"',
     'the tool environment variables are named in tools/ci/env_names.txt now that they share no prefix'),
    ('tools/ci/test_post_push_check.sh', "grep -E '^(DQ_|GIT_CONFIG_)'", 'grep -E "^GIT_CONFIG_|^($(paste -sd\'|\' "$(dirname "${BASH_SOURCE[0]}")/env_names.txt"))\\$"',
     'same'),
    ('tools/ci/gen_env_vars.py', 'NAME = r"((?:DQ|DMB)_[A-Z0-9_]*[A-Z0-9])"', 'NAME = r"(" + ENV + r")"', 'env names come from the registry'),
    ('tools/ci/gen_env_vars.py', 'r"(?:DQ|DMB)_[A-Z0-9_]+"', 'ENV', 'same'),
    ('tools/ci/gen_env_vars.py', 'OUT = "doc/env_vars.md"\n', 'OUT = "doc/env_vars.md"\n' + ENV_REGISTRY_SNIPPET, 'registry loader'),
    ('tools/ci/gen_env_vars.py', 'every DQ_* / DMB_* environment variable', 'every environment variable of the tooling (the names in tools/ci/env_names.txt, plus DMB_*)', 'doc'),
    ('tools/ci/gen_env_vars.py', '# Environment variables (DQ_*, DMB_*)', '# Environment variables', 'doc'),
    ('AGENTS.md', 'every `DQ_*`/`DMB_*` variable the tooling reads', 'every environment variable the tooling reads (named in `tools/ci/env_names.txt`, plus `DMB_*`)', 'doc'),
    ('code/tests/unit_tests/contract_tests.dm', ':DQ Lifecycle Test"', ':FluffStation Lifecycle Test"', 'a test board name'),
    ('code/tests/unit_tests/metrics_tests.dm', '"dq metrics test runtime"', '"metrics test runtime"', 'a test message'),
    ('code/tests/unit_tests/run_circle_cost.dm', '"dq test: a slow notice line', '"test: a slow notice line', 'a test message'),
    ('maps/southern_cross/southern_cross-1.dmm', '\n"pprobe" = (', '\n"dqp" = (', 'a map key code is not a name: put it back (a re-run of an older version)'),
    ('maps/southern_cross/southern_cross-1.dmm', '\npprobe\n', '\ndqp\n', 'same'),
    ('tools/analyze/src/lints/check_grep/parts_code_b.rs', '|slot_num|slot_id)\\b)"#)', '|legacy_slot_num|legacy_slot_id)\\b)"#)',
     'the lint banned the deleted dq_slot_num/dq_slot_id; the bare names are live (a re-run of an older version)'),
    ('tools/ci/lint_scopes.toml', '"equip_refusal = the equip pipeline', '"legacy_equip_refusal = the equip pipeline', 'the deleted dq_equip_refusal, as above'),
    ('tools/lib/dq_lock.sh', 'for the dq_* scripts', 'for the tool scripts', 'doc'),
]


ASSIGN_PROCS = ('belly_cycles', 'blood_color', 'catalogue_delay', 'chat_color_cache', 'cloaked', 'cloaked_selfimage', 'fluorescent',
                'forensic_data', 'hovering', 'moved_recently', 'parachute', 'was_bloodied')
RE_ASSIGN_CALL = re.compile(r'(?<![A-Za-z0-9_.])set_(' + '|'.join(ASSIGN_PROCS) + r')(?=\()|(?<=GLOBAL_PROC_REF\()set_(' + '|'.join(ASSIGN_PROCS) + r')(?=\))')


def fix_assign_procs():
    """A re-run on a tree an older version renamed: the global dq_set_<x> procs were spelled set_<x> there, which shadows the generated
    setter of <x>. A call through a dot is the generated setter and stays."""
    n = 0
    for f in tracked_files():
        if not f.endswith('.dm') or excluded(f):
            continue
        full = os.path.join(ROOT, f)
        t = open(full, encoding='utf8', errors='surrogateescape', newline='').read()
        if 'set_' not in t:
            continue
        u = RE_ASSIGN_CALL.sub(lambda m: 'assign_' + (m.group(1) or m.group(2)), t)
        if u != t:
            with open(full, 'w', encoding='utf8', errors='surrogateescape', newline='') as fh:
                fh.write(u)
            n += 1
    return n


def apply_patches(xf):
    for path, old, new, why in PATCHES:
        cur = path if os.path.exists(os.path.join(ROOT, path)) else '/'.join(xf(seg, path_mode=True) for seg in path.split('/'))
        full = os.path.join(ROOT, cur)
        if not os.path.exists(full):
            # a re-run on a tree this script already renamed: the file sits under its final name
            alt = '/'.join(OVERRIDES.get(seg[:-3] if seg.endswith('.sh') else seg, None) and
                           OVERRIDES[seg[:-3] if seg.endswith('.sh') else seg] + ('.sh' if seg.endswith('.sh') else '')
                           or seg.replace('dq_', '', 1) for seg in cur.split('/'))
            if os.path.exists(os.path.join(ROOT, alt)):
                cur, full = alt, os.path.join(ROOT, alt)
        if not os.path.exists(full):
            raise SystemExit('patch target missing: %s (%s)' % (path, cur))
        t = open(full, encoding='utf8', errors='surrogateescape', newline='').read()
        if new in t:
            continue                                   # already applied (an idempotent re-run)
        if t.count(old) != 1:
            raise SystemExit('patch for %s (%s): the text to replace occurs %d times: %r' % (cur, why, t.count(old), old[:80]))
        with open(full, 'w', encoding='utf8', errors='surrogateescape', newline='') as fh:
            fh.write(t.replace(old, new))


def write_env_registry(names):
    path = os.path.join(ROOT, ENV_NAMES_FILE)
    have = set()
    if os.path.exists(path):
        have = {ln.strip() for ln in open(path, encoding='utf8') if ln.strip()}
    allnames = sorted(have | set(names))
    with open(path, 'w', encoding='utf8', newline='\n') as fh:
        fh.write('\n'.join(allnames) + '\n')


def fam_of_env_check(tk, tok_fams):
    return 'tools' in tok_fams[tk] or 'rs' in tok_fams[tk]


GENERATORS = ('tools/build/gen_dme.py', 'tools/build/gen_mapping_dme.py', 'tools/build/gen_test_includes.py', 'tools/ci/gen_env_vars.py')


def run_generators():
    for g in GENERATORS:
        if os.path.exists(os.path.join(ROOT, g)):
            rc = subprocess.call([sys.executable, g], cwd=ROOT)
            print('%s: exit %d' % (g, rc))


# A re-run on a tree an older version renamed: names the build derives from another (renamed) name, fixed inside the one file that uses them.
RE_RUN_FIXES = [
    ('code/tests/unit_tests/lazy_state_tests.dm', r'(?<![A-Za-z0-9_.])burn_of\(', 'burn_tracker_of('),
    ('code/tests/unit_tests/lazy_state_tests.dm', r'(?<![A-Za-z0-9_.])burn_clear\(', 'burn_tracker_clear('),
    ('code/tests/unit_tests/lazy_state_tests.dm', r'(?<![A-Za-z0-9_.])tab_peek\(', 'tab_slot_peek('),
    ('code/tests/unit_tests/lazy_state_tests.dm', r'(?<![A-Za-z0-9_.])tab_of\(', 'tab_slot_of('),
    ('code/tests/unit_tests/construction_assembly_tests.dm', r'\bSTAGE_LONG_S(\d+)\b', r'STAGE_LONG_STAGE_S\1'),
]


def apply_re_run_fixes():
    for path, rx, repl in RE_RUN_FIXES:
        full = os.path.join(ROOT, path)
        if not os.path.exists(full):
            continue
        t = open(full, encoding='utf8', errors='surrogateescape', newline='').read()
        u = re.sub(rx, repl, t)
        if u != t:
            with open(full, 'w', encoding='utf8', errors='surrogateescape', newline='') as fh:
                fh.write(u)
            print('re-run fix: %s %s' % (path, rx))


CARGO_WORKSPACES = ('tools/dmb', 'tools/analyze', 'tools/mapcore', 'verdigris')


def refresh_cargo_locks():
    """A renamed crate or dependency moves lines in Cargo.lock; cargo rewrites the lock in its own order (offline, nothing is fetched)."""
    for ws in CARGO_WORKSPACES:
        manifest = os.path.join(ROOT, ws, 'Cargo.toml')
        if os.path.exists(manifest):
            rc = subprocess.call(['cargo', 'metadata', '--offline', '--format-version', '1', '--manifest-path', manifest],
                                 cwd=ROOT, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            print('cargo metadata %s: exit %d' % (ws, rc))


def post_steps():
    """Things the rename needs that are not renames: the legacy-lease shim and the line that sources it."""
    shim = os.path.join(ROOT, LEGACY_SHIM_FILES[0])
    os.makedirs(os.path.dirname(shim), exist_ok=True)
    with open(shim, 'w', newline='\n') as fh:
        fh.write(SHIM_TEXT)
    pool = os.path.join(ROOT, 'tools', 'lane_pool.sh')
    if not os.path.exists(pool):
        return
    t = open(pool, encoding='utf8', errors='surrogateescape', newline='').read()
    if 'legacy_cache_migrate_leases' in t:
        return
    dirvar = re.search(r'^(_\w*dir)="\$\{BASH_SOURCE\[0\]%/\*\}"', t, re.M)
    m = re.search(r'^STATE_DIR="[^\n]*\n', t, re.M)
    if not (dirvar and m):
        print('WARNING: could not place the legacy lease migration in tools/lane_pool.sh', file=sys.stderr)
        return
    line = ('[ -f "$%s/lib/legacy_cache.sh" ] && . "$%s/lib/legacy_cache.sh" && legacy_cache_migrate_leases "$STATE_DIR"'
            '   # leases taken under the old cache root stay valid\n' % (dirvar.group(1), dirvar.group(1)))
    t = t[:m.end()] + line + t[m.end():]
    with open(pool, 'w', encoding='utf8', errors='surrogateescape', newline='') as fh:
        fh.write(t)


def residue():
    rx = re.compile(r'(?i)deepquarry|deep quarry|deep_quarry|(?<![A-Za-z0-9])dq(?![a-z])|(?<![A-Za-z0-9])dq[a-z_-]|chomp')
    counts = collections.Counter()
    for f in tracked_files():
        if excluded(f):
            continue
        t = read_text(f)
        if t is None:
            continue
        for line in protect(t, []).splitlines():
            if rx.search(line):
                counts[f] += 1
    for f, n in counts.most_common():
        print('%6d %s' % (n, f))
    print('files with residue: %d' % len(counts))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--report', action='store_true')
    ap.add_argument('--apply', action='store_true')
    ap.add_argument('--force', action='store_true')
    ap.add_argument('--diff', metavar='OUT', help='write the changed lines (before/after) to OUT and change nothing')
    ap.add_argument('--residue', action='store_true', help='list what still names dq/deepquarry/chomp (tracked text files)')
    args = ap.parse_args()
    if not (args.report or args.apply or args.residue or args.diff):
        ap.error('one of --report, --apply, --residue')

    if args.residue:
        residue()
        return 0
    files = [f for f in tracked_files() if not excluded(f) and f not in LEGACY_SHIM_FILES]
    texts = {}
    for f in files:
        t = read_text(f)
        if t is not None:
            texts[f] = t

    # 1. every dq token that occurs, with its families
    tok_fams = collections.defaultdict(set)
    tok_count = collections.Counter()
    kebab_toks = collections.Counter()
    fam_tokens = collections.defaultdict(set)          # every token per family (for collision checks)
    dm_idents = set()
    i_roles = set()
    fixture_toks = set()
    fam_defs = collections.defaultdict(set)
    dm_pathset = set()
    env_like = set()
    prose_ok = ('.dm', '.dme', '.ts', '.tsx', '.js', '.scss', '.css', '.md', '.rs', '.py', '.sh', '.toml', '.yml', '.yaml', '.ps1',
                '.cmd', '.bat', '.txt', '.html', '.json', '.dmm', '.dmf', '.lock', '.cjs', '.mjs', '.jsx', '.sql', '.cfg')
    for f, t in texts.items():
        fam = family(f)
        stripped = protect(t, [])
        if fam == 'dm' and f.endswith(('.dm', '.dme')):
            dm_idents |= dm_code_idents(t)
            code = DM_COMMENT_STRING.sub(' ', t)
            if f.startswith('code/tests/'):
                for pm in DM_PATH.finditer(code):
                    segs = pm.group(1).split('/')[1:]
                    if segs and segs[0] in FIXTURE_ROOTS:
                        for sg in segs:
                            if sg in ('proc', 'verb', 'var'):
                                break
                            if default_new(sg) is not None:
                                fixture_toks.add(sg)
            for pm in DM_PATH.finditer(code):
                segs = pm.group(1).split('/')[1:]
                for i, sg in enumerate(segs):
                    if i > 0 and segs[i - 1] in ('proc', 'verb'):
                        i_roles.add(sg)
            i_roles.update(IDENT.findall(DM_PATH.sub(' ', code)))
        elif fam in ('web', 'rs', 'tools') and f.endswith(CODE_EXT + ('.cjs', '.mjs')):
            fam_defs[fam] |= generic_defs(stripped)
        if fam == 'dm':
            for p in dm_paths(t):
                dm_pathset.add(p)
        for tk in set(TOKEN.findall(stripped)):
            fam_tokens[fam].add(tk)
            n = default_new(tk, glued=f.endswith(CODE_EXT))
            if n is not None:
                tok_fams[tk].add(fam)
                tok_count[tk] += stripped.count(tk)
                if fam in ('tools', 'rs') and re.match(r'^DQ_[A-Z0-9_]*[A-Z0-9]$', tk):
                    env_like.add(tk)
            elif proj_new(tk) != tk:
                tok_fams[tk].add(fam)
        for kt in set(KEBAB.findall(stripped)):
            kn = kebab_new(kt)
            if kn is not None:
                kebab_toks[kt] += 1

    # file paths
    path_new = {}
    path_toks = collections.defaultdict(set)
    for f in files:
        for seg in f.split('/'):
            for tk in TOKEN.findall(protect(seg, [])):
                if default_new(tk) is not None or proj_new(tk) != tk:
                    path_toks[tk].add(f)
                    tok_fams[tk].add(family(f))

    # a type only the tests define is a fixture; a token any other file names is a real name, not a fixture
    for f, t in texts.items():
        if fixture_toks and not f.startswith('code/tests/') and ('dq' in t or 'DQ' in t or 'Dq' in t):
            fixture_toks.difference_update(TOKEN.findall(t))

    # 2. the token map
    token_map = {}
    final_map = {}
    for tk in tok_fams:
        n = OVERRIDES.get(tk)
        if n is None:
            n = default_new(tk)
        if (n is not None and tk.startswith('dq_') and 'dm' not in tok_fams[tk] and n in dm_idents
                and not OVERRIDES.get(tk)):
            n = 'legacy_' + n          # a deleted form only a lint rule or a doc still names: stripping its prefix would ban a live name
        if n is not None and tk not in OVERRIDES and tk.isupper() and 'DQ_' in tk:
            for old, new in OVERRIDES.items():            # STAGE_DEF(dq_long, s0) defines STAGE_DQ_LONG_S0: it follows the renamed stage
                if old.startswith('dq_') and ('_' + old.upper() + '_') in ('_' + tk + '_'):
                    n = ('_' + tk + '_').replace('_' + old.upper() + '_', '_' + new.upper() + '_')[1:-1]
                    break
        if n is not None and tk in fixture_toks and not n.startswith(FIXTURE_MARK):
            n = FIXTURE_MARK + n
        if n is not None:
            token_map[tk] = n
        final_map[tk] = proj_new(n if n is not None else tk)
    # names an earlier version of this script gave a fixture_ marker although a real (non-test) file uses them: a re-run on a
    # tree that already carries them takes the marker off again (a pristine run never adds it, see fixture_toks above)
    for old, new in FIXTURE_UNDO.items():
        if any(old in t for t in texts.values()) or any(old in f for f in tracked_files()):
            token_map[old] = new
            final_map[old] = new
    kebab_map = {}
    for kt in kebab_toks:
        base = KEBAB_OVERRIDES.get(kt) or kebab_new(kt)
        u = base.replace('-', '_')
        # an override of the underscore twin carries over (dq-analyze <-> dq_analyze)
        twin = kt.replace('-', '_')
        if twin in OVERRIDES:
            base = OVERRIDES[twin].replace('_', '-')
        kebab_map[kt] = base
    # the dq-prefixed forms of kebab names that are also underscore tokens are covered by token_map

    # 3. collisions
    problems = []
    renamed_olds = set(final_map)
    final_new = collections.defaultdict(list)
    for tk, n in final_map.items():
        final_new[n].append(tk)
    for n, olds in final_new.items():
        if len(olds) > 1 and any(o in token_map and default_new(o) is not None for o in olds):
            problems.append(('MERGE', ','.join(sorted(olds)), n, ''))
    for tk, n in sorted(final_map.items()):
        if tk in ACCEPTED:
            continue
        if not n or n[0].isdigit() or n in ('_',) or (n.lstrip('_') == ''):
            problems.append(('BADNAME', tk, n, ''))
            continue
        fams = tok_fams[tk]
        if 'dm' in fams and tk in i_roles and n in dm_idents and n not in renamed_olds:
            problems.append(('DM-IDENT', tk, n, ''))
        elif 'dm' in fams and tk in i_roles and n in DM_KEYWORDS:
            problems.append(('DM-BUILTIN', tk, n, ''))
        for fam in fams - {'dm', 'doc'}:
            if n in fam_defs[fam] and n not in renamed_olds:
                problems.append(('%s-TOKEN' % fam.upper(), tk, n, ''))
        if tk in env_like and fam_of_env_check(tk, tok_fams) and (n in GENERIC_ENV or '_' not in n):
            problems.append(('ENV-GENERIC', tk, n, ''))
    # DM type paths
    new_paths = collections.defaultdict(set)
    prefix_old = set()
    segs_cache = {}
    renaming_paths = []
    keep_prefixes = set()
    for p in dm_pathset:
        parts = p.split('/')[1:]
        if any(seg in final_map for seg in parts):
            renaming_paths.append(p)
        else:
            for i in range(1, len(parts) + 1):
                keep_prefixes.add('/' + '/'.join(parts[:i]))
    seen_new = {}
    for p in renaming_paths:
        parts = p.split('/')[1:]
        newparts = [final_map.get(s, s) for s in parts]
        # a proc/verb leaf is an identifier (checked above); only type segments are path-checked
        for i, s in enumerate(parts):
            if s in final_map and (i > 0 and parts[i - 1] in ('proc', 'verb')):
                continue
            if s in final_map and len(parts) > 1:
                newp = '/' + '/'.join(newparts[:i + 1])
                if newp in keep_prefixes:
                    problems.append(('DM-PATH', s, final_map[s], newp))
                key = newp
                oldp = '/' + '/'.join(parts[:i + 1])
                if key in seen_new and seen_new[key] != oldp:
                    problems.append(('DM-PATH-MERGE', s, final_map[s], newp))
                seen_new[key] = oldp

    # file paths
    xf = make_transform(token_map, kebab_map)
    all_paths = tracked_files()
    path_map = {}
    for f in all_paths:
        if excluded(f) or f in LEGACY_SHIM_FILES:
            continue
        nf = '/'.join(xf(seg, path_mode=True) for seg in f.split('/'))
        if nf != f:
            path_map[f] = nf
    unchanged = {f for f in all_paths if f not in path_map}
    newset = collections.defaultdict(list)
    for f, nf in path_map.items():
        newset[nf].append(f)
        if nf in unchanged:
            problems.append(('PATH-EXISTS', f, nf, ''))
    for nf, olds in newset.items():
        if len(olds) > 1:
            problems.append(('PATH-MERGE', ' & '.join(olds), nf, ''))

    # report
    if os.environ.get('RENAME_DUMP_KEBAB'):
        for k, v in sorted(kebab_map.items()):
            print('KEBAB', k, '->', v)
    # a token the first run already renamed (tools/rename/applied_tokens.txt) and that merged-in code uses again names the same thing:
    # its target existing in the tree is not a collision
    applied_file = os.path.join(ROOT, 'tools', 'rename', 'applied_tokens.txt')
    applied = set()
    if os.path.exists(applied_file):
        applied = {ln.strip() for ln in open(applied_file, encoding='utf8') if ln.strip()}
    problems = [p for p in problems if not (p[0] in ('DM-IDENT', 'DM-PATH', 'DM-BUILTIN') and p[1] in applied)]
    if args.apply and not [p for p in problems]:
        with open(applied_file, 'w', encoding='utf8', newline='\n') as fh:           # what this run renames is applied from now on
            fh.write('\n'.join(sorted(applied | set(token_map))) + '\n')
    print('tokens renamed: %d underscore, %d kebab; paths renamed: %d' % (len(token_map), len(kebab_map), len(path_map)))
    by_kind = collections.Counter(p[0] for p in problems)
    print('problems:', dict(by_kind))
    seen_t = set()
    for kind, tk, n, extra in sorted(problems):
        print('  %-12s %-50s -> %-40s %s' % (kind, tk, n, extra))
    if args.report:
        return 1 if problems else 0
    if args.diff:
        with open(args.diff, 'w', encoding='utf8', errors='surrogateescape') as out:
            for f, t in texts.items():
                nt = make_transform(token_map, kebab_map, is_dmm=f.endswith('.dmm'))(t)
                if nt != t:
                    for i, (a, b) in enumerate(zip(t.splitlines(), nt.splitlines())):
                        if a != b:
                            out.write('%s:%d\n- %s\n+ %s\n' % (f, i + 1, a[:300], b[:300]))
        return 0
    if problems and not args.force:
        print('unresolved collisions: add OVERRIDES (or use --force)')
        return 2

    # 4. apply: contents
    changed_files = 0
    changed_lines = 0
    tok_hits = collections.Counter()
    for f, t in texts.items():
        xfd = make_transform(token_map, kebab_map, is_dmm=f.endswith('.dmm'))
        nt = xfd(t)
        if nt != t:
            changed_files += 1
            changed_lines += sum(1 for a, b in zip(t.splitlines(), nt.splitlines()) if a != b)
            with open(f, 'wb') as fh:
                fh.write(nt.encode('utf8', 'surrogateescape'))
    # 5. apply: renames
    moved = 0
    for f, nf in sorted(path_map.items()):
        d = os.path.dirname(nf)
        if d:
            os.makedirs(d, exist_ok=True)
        subprocess.check_call(['git', 'mv', '-k', f, nf], cwd=ROOT)
        moved += 1
    apply_patches(xf)
    apply_re_run_fixes()
    print('assign procs fixed in %d files' % fix_assign_procs())
    write_env_registry(sorted({final_map[t] for t in env_like if t in final_map and token_map.get(t) is not None}))
    post_steps()
    run_generators()
    refresh_cargo_locks()
    print('contents changed: %d files, ~%d lines; files moved: %d; tokens renamed: %d' % (changed_files, changed_lines, moved, len(token_map) + len(kebab_map)))
    return 0


if __name__ == '__main__':
    sys.exit(main())
