// interface_probe.dm: the page's script, served by browse_rsc; it calls back with a Topic once it runs.
// The world serves it from its .rsc (a client without it in its cache selects it, 0x003c).
window.location = 'byond://?probe=page';
