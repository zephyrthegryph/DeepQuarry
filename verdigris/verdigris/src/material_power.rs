//! Bounded, double-precision electrical solve. No game objects or persistent
//! handles cross this boundary; DM owns topology, material state and energy.
use eyre::{Result, bail};

#[cfg_attr(feature = "inproc", derive(serde::Serialize, serde::Deserialize))]
pub struct Solution {
    pub voltages: Vec<f64>,
    pub residual: f64,
    pub iterations: usize,
}

pub fn solve(edges: &[(usize, usize, f64)], rhs: &[f64], initial: &[f64]) -> Result<Solution> {
    let n = rhs.len();
    if n == 0 || n > 32768 || edges.len() > 131072 || initial.len() != n {
        bail!("invalid material power graph dimensions");
    }
    if rhs.iter().chain(initial).any(|v| !v.is_finite()) {
        bail!("non-finite material power input");
    }
    let mut diagonal = vec![0.0; n];
    for &(a, b, r) in edges {
        if a >= n || b >= n || a == b || !r.is_finite() || r <= 0.0 {
            bail!("invalid material power edge");
        }
        diagonal[a] += 1.0 / r;
        diagonal[b] += 1.0 / r;
    }
    let multiply = |input: &[f64], output: &mut [f64]| {
        output.fill(0.0);
        for &(a, b, resistance) in edges {
            let current = (input[a] - input[b]) / resistance;
            if a != 0 {
                output[a] += current;
            }
            if b != 0 {
                output[b] -= current;
            }
        }
    };
    let mut voltage = initial.to_vec();
    voltage[0] = 0.0;
    let mut product = vec![0.0; n];
    multiply(&voltage, &mut product);
    let mut residual = vec![0.0; n];
    let mut direction = vec![0.0; n];
    let mut squared = 0.0;
    let mut rz = 0.0;
    let mut norm = 0.0;
    for i in 1..n {
        if diagonal[i] == 0.0 {
            if rhs[i] != 0.0 {
                bail!("load on disconnected material power vertex");
            }
            voltage[i] = 0.0;
            continue;
        }
        residual[i] = rhs[i] - product[i];
        direction[i] = residual[i] / diagonal[i];
        squared += residual[i] * residual[i];
        norm += rhs[i] * rhs[i];
        rz += residual[i] * direction[i];
    }
    // Material voltage drop is ultimately consumed as f32 and displayed as a
    // coarse efficiency/failure signal. A one-part-in-a-million residual made
    // station-scale cable meshes spend hundreds of iterations resolving noise
    // far below either representation's useful precision.
    let target = (norm * 5e-12).max(1e-13);
    let limit = (n * 2).min(4096).min(12_000_000 / edges.len().max(1));
    let mut iterations = 0;
    while squared > target && iterations < limit {
        iterations += 1;
        multiply(&direction, &mut product);
        let denominator: f64 = direction
            .iter()
            .zip(&product)
            .skip(1)
            .map(|(a, b)| a * b)
            .sum();
        if !denominator.is_finite() || denominator <= 0.0 {
            break;
        }
        let alpha = rz / denominator;
        let mut next_rz = 0.0;
        squared = 0.0;
        for i in 1..n {
            voltage[i] += alpha * direction[i];
            residual[i] -= alpha * product[i];
            squared += residual[i] * residual[i];
            if diagonal[i] > 0.0 {
                next_rz += residual[i] * residual[i] / diagonal[i];
            }
        }
        let beta = next_rz / rz.max(f64::MIN_POSITIVE);
        for i in 1..n {
            direction[i] = if diagonal[i] > 0.0 {
                residual[i] / diagonal[i] + beta * direction[i]
            } else {
                0.0
            };
        }
        rz = next_rz;
    }
    if !squared.is_finite()
        || voltage
            .iter()
            .any(|v| !v.is_finite() || v.abs() > f32::MAX as f64)
    {
        bail!("non-finite material power solution");
    }
    Ok(Solution {
        voltages: voltage,
        residual: squared.sqrt(),
        iterations,
    })
}

#[cfg(any(target_arch = "x86", feature = "inproc"))]
#[cfg(feature = "inproc")]
pub use ffi::{MaterialImage, save_material, restore_material};

#[cfg(any(target_arch = "x86", feature = "inproc"))]
mod ffi {
    use vg_host::prelude::*;
    use eyre::{Result, bail};
    use std::collections::{HashMap, HashSet};
    use std::sync::{
        Mutex, OnceLock,
        atomic::{AtomicU32, Ordering},
        mpsc,
    };
    use vg_ffi::held::HeldRead;

    enum WorkerRequest {
        Solve(SolveRequest),
        Drop(u32),
        #[cfg(feature = "inproc")]
        Capture(mpsc::Sender<Graphs>),
        #[cfg(feature = "inproc")]
        Install(Graphs, mpsc::Sender<()>),
    }

    struct SolveRequest {
        id: u32,
        generation: u32,
        topology: Option<Vec<(usize, usize, f64)>>,
        rhs: Vec<f64>,
        initial: Vec<f64>,
    }

    #[cfg_attr(feature = "inproc", derive(serde::Serialize, serde::Deserialize))]
    struct SolveResult {
        generation: u32,
        solution: Result<super::Solution, String>,
    }

    static NEXT_ID: AtomicU32 = AtomicU32::new(1);
    static REQUESTS: OnceLock<mpsc::Sender<WorkerRequest>> = OnceLock::new();
    static RESULTS: OnceLock<Mutex<HashMap<u32, SolveResult>>> = OnceLock::new();
    static BUSY: OnceLock<Mutex<HashSet<u32>>> = OnceLock::new();

    fn results() -> &'static Mutex<HashMap<u32, SolveResult>> {
        RESULTS.get_or_init(|| Mutex::new(HashMap::new()))
    }

    fn busy() -> &'static Mutex<HashSet<u32>> {
        BUSY.get_or_init(|| Mutex::new(HashSet::new()))
    }

    #[cfg(feature = "inproc")]
    type Graphs = HashMap<u32, Vec<(usize, usize, f64)>>;

    #[cfg(feature = "inproc")]
    #[derive(serde::Serialize, serde::Deserialize)]
    pub struct MaterialImage {
        next: u32,
        graphs: Graphs,
        busy: HashSet<u32>,
        results: HashMap<u32, SolveResult>,
    }

    #[cfg(feature = "inproc")]
    pub fn save_material() -> Result<MaterialImage> {
        let (tx, rx) = mpsc::channel();
        sender().send(WorkerRequest::Capture(tx)).map_err(|_| eyre::eyre!("power worker unavailable"))?;
        let graphs = rx.recv()?;
        let busy = busy().lock().map_err(|_| eyre::eyre!("power busy state poisoned"))?.clone();
        let output = results().lock().map_err(|_| eyre::eyre!("power output poisoned"))?;
        let results = output.iter().map(|(&id, r)| (id, SolveResult {
            generation: r.generation,
            solution: r.solution.as_ref().map(|s| super::Solution {
                voltages: s.voltages.clone(), residual: s.residual, iterations: s.iterations,
            }).map_err(Clone::clone),
        })).collect();
        Ok(MaterialImage { next: NEXT_ID.load(Ordering::Relaxed), graphs, busy, results })
    }

    #[cfg(feature = "inproc")]
    pub fn restore_material(image: MaterialImage) -> Result<()> {
        let (tx, rx) = mpsc::channel();
        sender().send(WorkerRequest::Install(image.graphs, tx)).map_err(|_| eyre::eyre!("power worker unavailable"))?;
        rx.recv()?;
        NEXT_ID.store(image.next, Ordering::Relaxed);
        *busy().lock().map_err(|_| eyre::eyre!("power busy state poisoned"))? = image.busy;
        *results().lock().map_err(|_| eyre::eyre!("power output poisoned"))? = image.results;
        Ok(())
    }

    fn sender() -> &'static mpsc::Sender<WorkerRequest> {
        REQUESTS.get_or_init(|| {
            let (sender, receiver) = mpsc::channel::<WorkerRequest>();
            std::thread::Builder::new()
                .name("verdigris-material-power".to_string())
                .spawn(move || {
                    let mut graphs: HashMap<u32, Vec<(usize, usize, f64)>> = HashMap::new();
                    while let Ok(message) = receiver.recv() {
                        let request = match message {
                            WorkerRequest::Solve(request) => request,
                            WorkerRequest::Drop(id) => { graphs.remove(&id); continue; }
                            #[cfg(feature = "inproc")]
                            WorkerRequest::Capture(reply) => { let _ = reply.send(graphs.clone()); continue; }
                            #[cfg(feature = "inproc")]
                            WorkerRequest::Install(saved, reply) => { graphs = saved; let _ = reply.send(()); continue; }
                        };
                        if let Some(topology) = request.topology {
                            graphs.insert(request.id, topology);
                        }
                        let solution = match graphs.get(&request.id) {
                            Some(edges) => super::solve(edges, &request.rhs, &request.initial)
                                .map_err(|error| format!("{error:#}")),
                            None => Err("material power graph has no topology".to_string()),
                        };
                        if let Ok(mut output) = results().lock() {
                            output.insert(
                                request.id,
                                SolveResult {
                                    generation: request.generation,
                                    solution,
                                },
                            );
                        }
                    }
                })
                .expect("material power worker thread must start");
            sender
        })
    }

    #[cfg(all(test, feature = "inproc"))]
    #[test]
    fn checkpoint_preserves_solver_output_and_reusable_topology() {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let solve = |generation, topology| {
            sender().send(WorkerRequest::Solve(SolveRequest {
                id,
                generation,
                topology,
                rhs: vec![2.0, -2.0],
                initial: vec![0.0; 2],
            })).unwrap();
        };
        solve(1, Some(vec![(0, 1, 1.0)]));
        let saved = save_material().unwrap();
        assert!(saved.results[&id].solution.is_ok());
        sender().send(WorkerRequest::Drop(id)).unwrap();
        results().lock().unwrap().remove(&id);
        restore_material(saved).unwrap();
        assert_eq!(results().lock().unwrap()[&id].generation, 1);
        solve(2, None);
        let resumed = save_material().unwrap();
        assert_eq!(resumed.results[&id].generation, 2);
        assert!(resumed.results[&id].solution.as_ref().unwrap().residual < 1e-8);
        sender().send(WorkerRequest::Drop(id)).unwrap();
        results().lock().unwrap().remove(&id);
    }

    fn numbers(value: HostValue) -> Result<Vec<f64>> {
        value
            .held_list()?
            .into_iter()
            .map(|v| {
                Ok(if v.is_null() {
                    0.0
                } else {
                    f64::from(v.get_number()?)
                })
            })
            .collect()
    }

    fn edges(value: HostValue) -> Result<Vec<(usize, usize, f64)>> {
        let flat = numbers(value)?;
        if flat.len() % 3 != 0 {
            bail!("material power edges must be triples");
        }
        let mut edges = Vec::with_capacity(flat.len() / 3);
        for edge in flat.chunks_exact(3) {
            if edge[0] < 1.0 || edge[1] < 1.0 || edge[0].fract() != 0.0 || edge[1].fract() != 0.0 {
                bail!("material power indices must be positive integers");
            }
            edges.push((edge[0] as usize - 1, edge[1] as usize - 1, edge[2]));
        }
        Ok(edges)
    }

    /// @dm-health returns num
    /// @dm-signature (handle: num, topology: list(num), loads: list(num), warm: list(num), generation: num) -> num
    #[auxmacros::bind("/proc/submit_material_power_graph")]
    fn submit_material_power_graph(
        handle: HostValue,
        topology: HostValue,
        loads: HostValue,
        warm: HostValue,
        generation: HostValue,
    ) -> Result<HostValue> {
        let mut id = vg_ffi::arg::whole(&handle, "material power handle")?;
        if id == 0 {
            id = NEXT_ID.fetch_add(1, Ordering::Relaxed).max(1);
        }
        let flat_topology = topology.held_list()?;
        let parsed_topology = if flat_topology.is_empty() {
            None
        } else {
            Some(edges(topology)?)
        };
        let rhs = numbers(loads)?;
        let initial = numbers(warm)?;
        {
            let mut active = busy()
                .lock()
                .map_err(|_| eyre::eyre!("material power busy lock poisoned"))?;
            if !active.insert(id) {
                return Ok(HostValue::from(0.0));
            }
        }
        let request = SolveRequest {
            id,
            generation: vg_ffi::arg::whole(&generation, "generation")?,
            topology: parsed_topology,
            rhs,
            initial,
        };
        if sender().send(WorkerRequest::Solve(request)).is_err() {
            if let Ok(mut active) = busy().lock() {
                active.remove(&id);
            }
            bail!("material power worker stopped");
        }
        Ok(HostValue::from(id as f32))
    }

    /// @dm-signature (handle: num) -> num
    #[auxmacros::bind("/proc/drop_material_power_graph")]
    fn drop_material_power_graph(handle: HostValue) -> Result<HostValue> {
        let id = vg_ffi::arg::whole(&handle, "material power handle")?;
        if id == 0 {
            return Ok(HostValue::from(0.0));
        }
        if let Ok(mut active) = busy().lock() {
            active.remove(&id);
        }
        if let Ok(mut output) = results().lock() {
            output.remove(&id);
        }
        sender()
            .send(WorkerRequest::Drop(id))
            .map_err(|_| eyre::eyre!("material power worker stopped"))?;
        Ok(HostValue::from(1.0))
    }

    /// @dm-signature (handle: num) -> list
    #[auxmacros::bind("/proc/poll_material_power_graph")]
    fn poll_material_power_graph(handle: HostValue) -> Result<HostValue> {
        let id = vg_ffi::arg::whole(&handle, "material power handle")?;
        let result = results()
            .lock()
            .map_err(|_| eyre::eyre!("material power result lock poisoned"))?
            .remove(&id);
        let Some(result) = result else {
            return Ok(vg_ffi::held::hand_list(&[])?);
        };
        if let Ok(mut active) = busy().lock() {
            active.remove(&id);
        }
        let solution = result.solution.map_err(|error| eyre::eyre!(error))?;
        let mut output = Vec::with_capacity(solution.voltages.len() + 3);
        output.push(HostValue::from(result.generation as f32));
        output.push(HostValue::from(solution.residual as f32));
        output.push(HostValue::from(solution.iterations as f32));
        output.extend(
            solution
                .voltages
                .into_iter()
                .map(|value| HostValue::from(value as f32)),
        );
        Ok(vg_ffi::held::hand_list(&output)?)
    }

    /// @dm-signature (topology: list(num), loads: list(num), warm: list(num)) -> list
    #[auxmacros::bind("/proc/solve_material_power_graph")]
    fn solve_material_power_graph(
        topology: HostValue,
        loads: HostValue,
        warm: HostValue,
    ) -> Result<HostValue> {
        let flat = numbers(topology)?;
        let rhs = numbers(loads)?;
        let initial = numbers(warm)?;
        if flat.len() % 3 != 0 {
            bail!("material power edges must be triples");
        }
        let mut edges = Vec::with_capacity(flat.len() / 3);
        for edge in flat.chunks_exact(3) {
            if edge[0] < 1.0 || edge[1] < 1.0 || edge[0].fract() != 0.0 || edge[1].fract() != 0.0 {
                bail!("material power indices must be positive integers");
            }
            edges.push((edge[0] as usize - 1, edge[1] as usize - 1, edge[2]));
        }
        let solution = super::solve(&edges, &rhs, &initial)?;
        let mut output = Vec::with_capacity(rhs.len() + 2);
        output.push(HostValue::from(solution.residual as f32));
        output.push(HostValue::from(solution.iterations as f32));
        output.extend(
            solution
                .voltages
                .into_iter()
                .map(|v| HostValue::from(v as f32)),
        );
        Ok(vg_ffi::held::hand_list(&output)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn branches_loops_and_warm_start() {
        let edges = [(0, 1, 1.0), (1, 3, 1.0), (0, 2, 1.0), (2, 3, 1.0)];
        let rhs = [10.0, 0.0, 0.0, -10.0];
        let solution = solve(&edges, &rhs, &[0.0; 4]).unwrap();
        assert!(solution.residual < 1e-8);
        for &(a, b, r) in &edges {
            assert!(((solution.voltages[a] - solution.voltages[b]) / r - 5.0).abs() < 1e-8);
        }
        assert_eq!(
            solve(&edges, &rhs, &solution.voltages).unwrap().iterations,
            0
        );
    }

    #[test]
    fn station_scale_mesh_converges() {
        let width = 40;
        let n = width * width;
        let mut edges = Vec::new();
        for y in 0..width {
            for x in 0..width {
                let a = y * width + x;
                if x + 1 < width {
                    edges.push((a, a + 1, 0.0001));
                }
                if y + 1 < width {
                    edges.push((a, a + width, 0.0002));
                }
            }
        }
        let mut rhs = vec![-1.0; n];
        rhs[0] = (n - 1) as f64;
        let result = solve(&edges, &rhs, &vec![0.0; n]).unwrap();
        assert!(result.residual < 0.0001, "{}", result.residual);
        assert!(result.iterations < n);
        assert!(result.voltages.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn malformed_inputs_are_rejected() {
        assert!(solve(&[(0, 2, 1.0)], &[0.0; 2], &[0.0; 2]).is_err());
        assert!(solve(&[(0, 1, -1.0)], &[0.0; 2], &[0.0; 2]).is_err());
        assert!(solve(&[(0, 1, f64::NAN)], &[0.0; 2], &[0.0; 2]).is_err());
        assert!(solve(&[], &[0.0, 1.0], &[0.0; 2]).is_err());
    }
}
