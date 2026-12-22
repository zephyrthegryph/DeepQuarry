# Department gameplay review

14 December 2026 · Source review of the framework branch · Proposal

## What a round should feel like

Keep [Extended](../../../code/content/gamemodes/extended/extended.dm) open-ended. A player should be able to spend a whole shift running the bar, roleplaying a patient or exploring. For players looking for direction, the station should answer three questions immediately. Who needs me? What can I do with this crew? What changed because I did it?

The strongest play already present is making a consequential decision with someone else. A sponsor wants higher output while a union representative wants the crystal kept safe. A metallurgist can choose how to meet a specification. A doctor has different information at the bedside and in a scanner. The weak point is the handoff. The game frequently measures an input to the decision and loses the useful result.

These findings come from tracing producers, requirements and interfaces. They establish what can earn credit. They do not measure how often players get bored, which jobs are actually staffed or how often any particular grant appears. All balance numbers proposed below are starting values for playtests.

## First fix what counts

### 1. Science can do better work and receive less credit

[Research income](../../../code/content/research/research_service.dm) pays once when at least one server works. At the [default rate](../../../code/defines/content/research.dm) of 0.4 points per second, 15 minutes yields 360. The [breakthrough rule](../../../code/content/contracts/opportunity_broker/research_breakthrough.dm) asks for 4,500 points spent in that window and three distinct nodes. At standard prices of 40–200, even at the upper end it takes 23 purchases. Banked points, samples and anomalies can add spending power. The threshold still favors hoarding for a burst. The individual fact cap of 2,500 is above every standard tier.

The [console](../../../code/content/research/tg/rdconsole.dm) reports the discounted price. The [research queue](../../../code/content/research/research_service.dm) calls the [techweb](../../../code/content/research/tg/techwebs/_techweb.dm) directly, bypassing that report. A lab that performs the experiment to make a node free and queues the unlock can lose credit twice. Personal commissions also read the same milestone.

* Have the successful techweb unlock report once per web and node. Carry the requesting operator and station console through the queue. Exclude starting grants, administrative unlocks and copied webs. Keep actual spend for accounting.
* Trial a grant after three distinct unlocks in 15 minutes with at least one linked experiment or field sample. Give an alternate route for a late shift with most nodes unlocked, such as two first deployments of distinct designs. A working server should still give a small crew a way forward.
* Show the requesting department beside each relevant design and let a scientist offer an existing design immediately. Avoid always asking for the highest tier.
* Test direct, queued and fully discounted unlocks on the same web. Each should produce one eligible fact, even if the operator has since logged out.

### 2. Clinical improvement and clinical work get conflated

The [outcome producer](../../../code/world/systems/contracts_medical_trial_api.dm) reports qualifying severity drops of at least one from a baseline of 15 or more, with Medical as the department and no clinician actor. The [filter](../../../code/content/contracts/medical_trial.dm) excludes wounds, lesions and loads. This is useful for tracking trial conditions. It is a weak basis for the [Occupational Recovery Program](../../../code/content/contracts/department_programs/occupational_recovery.dm). The event does not prove occupational exposure or treatment. The same net improvement in small increments can earn less. A successful trauma rescue may supply no matching outcome at all.

The [caseload rule](../../../code/content/contracts/opportunity_broker/medical_caseload.dm) requires 150 improvement across at least four facts, three patients and two condition types in 12 minutes. [Aftercare](../../../code/content/contracts/opportunity_contracts.dm) then needs another improvement and scan for the named subjects. A cured patient has little reason or ability to improve again. This creates pressure to leave work unfinished.

* Keep the existing [diagnosis profiles and trends](../../../code/content/medical/diagnosis/diagnose.dm). A paramedic identifies a threat and stabilizes it, a clinician chooses treatment, and the patient can leave once safe. Track these as distinct contributions to one episode.
* Compare baseline and sustained recovery by episode, crediting an actual intervention or rescue. Record spontaneous improvement for clinical history without awarding a fictitious operator. Support stabilization of worsening cases even when severity stays flat.
* Accept recovery confirmed by a later stable reading, discharge or an appropriate handoff. Never require a recovered player to come back for more treatment. If someone leaves, close their case with credit for verified work and offer a substitute for outstanding activity. Keep identifiers on medical screens and counts on public boards.
* Test a treated wound, gradual recovery, natural recovery, a patient already recovered at acceptance and a patient who disconnects. A player who declines participation still gets full care.

### 3. Staffing can scale while the work remains impossible

The [social role planner](../../../code/content/contracts/social_framework.dm) reduces minimum participants. [Program targets](../../../code/content/contracts/department_programs/helpers.dm) can be decided when the offer is built from living clients. The [initial catalog](../../../code/world/systems/contracts.dm) starts at system initialization. A standing offer can outlive that roster. [Equipment Commission](../../../code/content/contracts/department_programs/applied_chemistry.dm) still needs three customer departments and four items worth 900 in total. [Mutual Aid](../../../code/content/contracts/department_programs/mutual_aid.dm) still needs three funded departments to produce items. Reducing a role count does nothing to make a third recipient appear.

* Use the existing [acceptance and amendment hooks](../../../code/content/contracts/contract.dm) and [outcome precedent](../../../code/content/contracts/department_outcomes/outcome.dm). Preview terms against active eligible recipients, available machines and budget. Revalidate on acceptance, display changed terms for confirmation and freeze them. Never increase quotas mid-job.
* Offer a smaller paid pilot to one customer, an expanded rollout for several, or an unclaimed internal request when the sponsor cannot reasonably be satisfied. On a departure, allow substitution, proportional settlement or a no-fault exit. Preserve completed evidence and prevent cycling the roster for rewards.
* Show blockers on the [PDA](../../../tgui/packages/tgui/interfaces/Pda/pda_screens/pda_contracts.tsx) before acceptance. Test a standing offer created empty, accepted by a crew of three, then expanded to twelve and reduced to two.

### 4. Operational use needs an outcome

[Equipment adoption](../../../code/content/economy/service_invoices.dm) listens for self-use and item attacks, checks the customer or department, then marks the item adopted. Those signals alone cannot prove a scanner produced a reading, a prosthetic restored function or a component was installed. Passive equipment may never emit either signal. [Mutual Aid](../../../code/content/contracts/department_programs/mutual_aid.dm) joins funding to production by department, so an unrelated product of sufficient value can qualify.

* Separate sale, delivery and commissioning. Give the seller normal sale proceeds. Award the sponsor bonus when an identified purchased item produces its first relevant result. Use installation, completed analysis or successful service as evidence. Offer an explicit recipient sign-off for bespoke work with no instrumented result, with a smaller bonus.
* Carry the project and physical item or batch identity through the existing evidence system. Do not require every product in the game to have a bespoke contract. The PDA should say e.g. “Delivered to Medical. Waiting for the first completed scan.” Repeated activation, resale and refunds must not multiply credit.

## Give Engineering a reason to succeed early

The [power rule](../../../code/content/contracts/opportunity_broker/power_disruption.dm) needs four distinct APCs across three areas in four minutes. [Atmos](../../../code/content/contracts/opportunity_broker/atmos_disruption.dm) needs three alarm services across two areas. These are good major incident thresholds. A technician who prevents an outage from spreading never triggers that particular follow-up. A fully powered APC also tells us little about the machine that the patient or customer needs. The [restoration requirement](../../../code/content/contracts/opportunity_contracts.dm) wants all three channels for two minutes, so sensible load shedding can appear unsuccessful.

Keep emergency response immediate and independent of the sponsor. The system already [replays work after a trigger](../../../code/world/systems/contracts.dm) on acceptance. Extend that principle to prevention. Surface a battery trending toward depletion under real load, recurring air loss or a known single point of failure. Offer a planned intervention when telemetry supports it. Verify the critical equipment remained available, a standby supply took over or the repaired room sustained safe conditions. Pay once per incident and suppress repeat rewards for toggling the same fault. Track time to restore the affected service separately from time to restore the entire area.

Keep [alternative fuel](../../../code/content/contracts/department_programs/alternative_fuel.dm), the [safety watch](../../../code/content/contracts/department_outcomes/engineering_safety_watch.dm) and [recorded qualification](../../../code/content/contracts/engineering_qualification.dm). These offer genuine tradeoffs and skill. Reserve printing and faxing for a sponsor who explicitly buys certified records. A local engineer should see which limit failed on the instrument during the test.

## Specialties worth playing

[Jobs](../../../code/content/jobs/job/department.dm) can already belong to several departments. Some specialties are jobs and others are alternate titles. Preserve that distinction. Let players volunteer for a task from their PDA or the relevant machine without changing access. Advertise the output they can supply. No exclusive permissions, new currencies or extra supervisors are needed.

| Specialty | Decision to give the player | Who benefits |
|---|---|---|
| Paramedicine and surgery | Stabilize for transport or request a bedside intervention based on trend and travel time | The receiving clinician sees what changed en route |
| Chemistry and genetics | Choose a standard supply, a tailored preparation or a consented trial with follow-up | Patient and treating doctor see efficacy and side effects |
| Psychiatry | Offer opt-in counseling or a confidential return-to-duty consultation | The player controls disclosure. No diagnoses or sessions required for progression |
| Robotics | Repair a prosthetic in place or commission a replacement | Medical verifies restored function, Cargo can reclaim parts |
| Xenobotany and xenobiology | Compare a locally produced substitute with an imported ingredient or material | Chemistry or Manufacturing gets a usable alternative with known tradeoffs |
| Exploration, mining and materials | Sell a rare sample, analyze it or reserve the batch for a local build | Cargo and Science negotiate what is worth keeping |
| Power, Atmos and maintenance | Choose load priority, isolate a zone or schedule a safe shutdown | The affected department can plan around actual downtime |
| Service, Command and Cargo | Fund a public meal, sell stock locally or fill an export order | Service supplies a social gathering and customers choose whether to participate |

One generalist may cover multiple tasks. A specialist should offer better information, an alternate method or a better outcome. A solo player should always have a viable basic route. Keep personal sponsor conflicts such as [Cargo retention](../../../code/content/contracts/department_outcomes/cargo_local_priority.dm) versus [freight](../../../code/content/contracts/department_outcomes/cargo_freight_portfolio.dm), with a clear explanation of what each option costs the station. Never reward denying essential care or intentionally creating a crisis.

## One playable round to prototype

**Opening.** Medical wants dependable scanner power for a planned clinic. Its area has poor battery reserve under load. Show this on the existing department board with location, requester, current reading and the next useful action. If the room is healthy, offer a voluntary backup test. Do not roll a mandatory outage.

**Decision.** Engineering can fit a spare now, reroute a circuit during a planned interruption, or ask Science for a more efficient assembly. Cargo can commit the scarce material or keep its export order. Command may fund the trade. Every option leaves Medical functional, with differences in cost, downtime and headroom.

**Follow-through.** Science already has [material specifications](../../../code/content/contracts/department_programs/advanced_alloy_trial.dm) and Cargo can [track an exact batch](../../../code/content/contracts/department_programs/extreme_service_material.dm). Connect one such batch to an installed component. The surgical stock specification currently offers evaluator roles to Engineering, Cargo and Security. Add Medical for that profile. Let a clinician test a tool on a training fixture without needing a live patient. Credit the receiving department and the maker.

**Payoff.** Show the next shift member “Scanner remained available through switchover. Backup time rose from 2 to 8 minutes. Cargo deferred one shipment.” These are illustrative readings. Show actual measurements in game. A cheaper repair earns its own result. A failed test leaves a diagnosis and a repair request. Once the service is healthy, close the incident. Give the crew room to socialize.

**With two players.** One engineer and one doctor can use a spare and verify switchover together. No research, order, manager approval or manufactured injury is required. If the doctor leaves, a machine self-test can close the technical work. The doctor gets credit for work already performed.

**With a busy crew.** Let teams pursue competing solutions in parallel. Late joiners see completed work, what is still needed and whom to contact. Limit station-wide notifications to important changes. Allow people to mute or decline suggested tasks. Finish with a short account of services saved, inventions in use, exports sacrificed and people helped, without patient names or an individual leaderboard. Keep [round completion](../../../code/world/systems/ticker.dm) independent of project completion.

## Delivery order and playtest

1. Correct direct versus queued milestone reporting, grant scale, eligible departments and acceptance-time feasibility. Add tests that use actual node prices, a changing roster and a real clinic case.
2. Prototype one scanner backup project using existing PDA offers, timed service observations, invoices and physical evidence. Let the board explain missing evidence and offer an alternative. Avoid a parallel quest system.
3. Compare shifts with two, six and twelve players, including one late join and one departure. Observe the time to a useful first action, offers impossible when accepted, useful work done before acceptance that went uncredited, distinct players using another department's output, and time patients spend waiting for paperwork. Record declines separately from failures.
4. Expand to trauma handoff and alloy commissioning only if players can describe who benefited and why they chose their approach. If the best strategy becomes clicking an item, delaying a rescue, farming a fault or waiting for another job to log in, revise the incentive first.
