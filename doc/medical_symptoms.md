# Symptom and examination reference

The patient sees private cues together as “You experience …” while conscious. Hover over the health doll or click for an overview. Shift-click checks the selected part. Inspect another nearby humanoid for close checks. Coverage can hide findings. The general glance lists up to three signs. Severe and critical thresholds apply only to that general glance. The examiner sees “You notice …” for grouped visible signs. The scanner column gives the phrase when the instrument supports that biology and the finding passes its filters. A phrase in this catalog does not guarantee that the symptom rolled or that its condition is currently active.

For a local condition the affected organ or its parent limb takes precedence over the default site. Systemic swarm findings can appear across the surface. A machine response check applies a small load. A swarm check tests cohesion. Private tenderness goes only to the patient.

## Using the examination menu

Stand adjacent and open Inspect on the patient. In Body, Check pupils chooses the eyes and Listen to breathing chooses the chest. The pupil check compares pupil size on another patient. Use a lit penlight on the selected eyes to check reaction to light. To inspect a specific site, select it on the targeting silhouette before opening Inspect. A biological limb supports reflex testing. A mechanical or nanite part supports listening and a response test. Uncover the part first. The hands-on checks take two seconds.

## Instruments

| Method | What it adds |
|---|---|
| Lit penlight or flashlight aimed at eyes | Light reaction, timing and visible damage, alongside the same pupil size and asymmetry as Inspect. Mechanical optics use technical observations. |
| Stethoscope on chest in Help | Heart sounds and approximate rate, assisted or mechanical pump sounds and amplified respiratory detail. |
| Stethoscope on abdomen in Help | Digestive sounds and localized abnormal sounds. |
| Stethoscope on synthetic or swarm parts | The same part-specific sound observations as Listen to part. |
| Thermometer, pressure cuff and pulse oximeter | Single measurements from the physiology used by reports. The handheld pulse has up to three bpm of measurement noise. |
| Medical HUD and suit sensors | The HUD adds pulse to a glance. Suit telemetry also measures temperature and oxygen saturation. |
| Vitals monitor | Continuous physiology including respiratory rate and rhythm. |
| Health analyzer | Basic surface findings, improved pressure and localization, advanced internal imaging and rhythm, phasic laboratory signs. |
| Body scanner and operating console | Internal findings and vital measurements. The body scanner includes laboratory signs. |
| Cyborg analyzer | Synthetic faults or swarm telemetry, including mixed limbs. |
| Mass spectrometer | Trace chemicals and laboratory signs recorded at blood collection. The advanced version includes chemical amounts. |
| Kiosk and sleepers | Automated triage. The kiosk also uses internal imaging. |

### Adding observations

Use the symptom's audience flags and site. Put unaided breathing sounds in `breath_line` and more precise sounds in `scope_line`. Use `pupil_check` for signs restricted to a close pupil check and signed `pupil_effect` for changes in pupil size. A drug declares its own signed minimum dose in `pupil_threshold`. Negative values constrict and positive values dilate. A dose in either compartment qualifies once per reagent. Use `scanner_senses` and `scanner_vitals` to require instrument capabilities. Only explicit `PRESENT_LAB` signs can travel with blood samples.

## Feedback

The doll uses the strongest weighted condition severity at each site plus eight points per additional distinct private symptom, up to twenty extra points. Yellow is below 25, orange starts at 25 and red starts at 50. A stronger injury color takes precedence. A systemic warning follows the body's biology and does not recolor unlike prostheses.

The strongest active visual effect starts at weighted severity 25. Dizziness, confusion and blurred vision cause haze. Fatigue, drowsiness, choking, labored breathing and synthetic low power narrow the view. Synthetic error chatter and swarm control errors add static. Chills, jitteriness, neurotoxic tremor and convulsions can cause a brief visible shake at condition severity 25 or more. The animation has an eight-second shared cooldown.

Handheld chat omits extended clinical text and treatment hints. The underlying detailed reports retain them where supported. Blood contamination requires lab capability, internal lesions require imaging or the appropriate diagnostic bus, and rhythm findings require rhythm monitoring.

## Organic and general

| Symptom | Site | Private wording | Visual wording | Other examination | Instrument wording |
|---|---|---|---|---|---|
| abdominal tenderness | Abdomen | abdominal tenderness | — | Patient on pressure — The abdomen is tender where pressure is applied. | increased abdominal muscle tension under pressure |
| abnormal cardiac rhythm | General | — | — | Grouping entry only | — |
| absent breath sounds | Chest | — | no chest movement | Touch — You feel no chest movement.<br>Listen — You hear no air movement. | no spontaneous respiration |
| absent pulse | Head | — | grey skin | — | no palpable pulse |
| absent reflex | Affected part | — | — | Reflex — There is no visible response to a light tap. | no reflex response in the tested limb |
| agonal gasping | Chest | — | isolated, irregular gasps | Listen — Long silences separate isolated gasps. | agonal respirations |
| asystole | General | — | — | — | no detectable cardiac electrical activity |
| blurred vision | Eyes | blurred vision | — | — | — |
| bone ache | Affected part | a deep ache in the bone | — | — | deep bone ache |
| bone crepitus | Affected part | — | — | Touch — There is a grating sensation beneath your fingers. | grating and abnormal mobility at the injury site |
| burning limb | Affected part | a burning sensation in the limb | — | — | — |
| chills | General | chills | shivering | — | — |
| choking | Chest | difficulty getting air in | obstructed breathing | Listen — Air movement sounds obstructed. | restricted upper airway flow |
| cloudy eye | Eyes | — | cloudy eye (targeted) | — | reduced retinal definition |
| cold, mottled skin | Affected part | — | mottled skin (targeted) | Touch — The skin is unusually cold to the touch. | patchy discoloration with reduced tissue perfusion |
| component fault | General | — | — | — | internal component fault in prosthetic organ |
| confusion | Head | brief gaps in concentration | a gaze that drifts out of focus | — | — |
| convulsions | General | convulsions | convulsions | — | convulsions |
| crushing chest pain | Chest | crushing chest pain | — | — | — |
| cyanosis | Mouth | — | bluish lips and fingertips (severe) | — | cyanosis of the lips and extremities |
| diminished breath sounds | Chest | — | — | Listen — Breathing sounds quieter than expected.<br>Stethoscope — Breath sounds are much quieter on one side. | unilateral loss of breath sounds |
| dizziness | Head | dizziness | — | — | — |
| drowsiness | Head | heavy eyelids and difficulty staying awake | drooping eyelids (severe) | — | reduced response to stimulation |
| early radiation burns | Affected part | — | raw skin (targeted) | Touch — The skin feels hot and tight. | patchy superficial skin damage |
| elevated radiation reading | General | — | — | — | elevated radiation in tissue |
| external bleeding | Affected part | — | heavy bleeding | Touch — Fresh blood wets the surface. | active external blood loss |
| facial swelling | Head | tightness across the face | facial swelling (severe) | Touch — The soft tissue is swollen. | angioedema of the face and tongue |
| fatigue | General | fatigue | — | — | — |
| feverish sensation | Head | waves of heat | flushing and sweat (severe) | — | — |
| genetic instability | General | — | — | — | chromosome abnormalities in sampled cells |
| headache | Head | a headache | — | — | — |
| internal pressure | General | a deep pressure inside the body | — | — | — |
| ischemic organ injury | General | — | — | — | hypoperfused organ tissue with ischemic damage |
| jaundice | Eyes | — | yellowing of the whites of the eyes (targeted) | — | yellow discoloration of the sclera |
| jitteriness | Hands | small involuntary twitches | small, restless finger movements (targeted) | — | — |
| labored breathing | Chest | labored breathing | laboured breathing | Touch — The chest heaves with each breath.<br>Listen — Each breath comes with audible effort. | severely labored respiration |
| limb weakness | Affected part | — | limp limb (severe) | Touch — The limb offers little resistance to movement. | reduced force in affected limb |
| localised inflammation | Affected part | — | localized redness and swelling (targeted) | Touch — The tissue is warm and swollen. | local warmth, redness and swelling |
| nausea | Abdomen | nausea | — | — | — |
| neurotoxic tremor | Hands | an involuntary hand tremor | hand tremor (targeted) | Touch — A fine tremor runs through the hand. | fine repetitive hand movements |
| numb arm | Affected part or arms | numbness in the arm | — | — | reduced sensory response in arm |
| numb leg | Affected part or legs | numbness in the leg | — | — | reduced sensory response in leg |
| organ contusion | General | — | — | — | contused organ tissue |
| organ laceration | General | — | — | — | torn organ tissue with active internal bleeding |
| organ lesion | General | — | — | Grouping entry only | — |
| organ necrosis | General | — | — | — | nonviable organ tissue |
| organ perforation | General | — | — | — | perforated hollow organ leaking into the body cavity |
| pallor | Mouth | — | pallor | — | abnormally pale skin |
| palpitations | Chest | a pounding or skipping heartbeat | — | — | irregular cardiac rhythm |
| post-arrest sinus rhythm | General | — | — | — | sinus rhythm with post-arrest ectopy |
| sharp chest pain | Chest | sharp chest pain | — | — | — |
| sharp pain | Affected part | sharp pain | — | — | — |
| shortness of breath | Chest | shortness of breath | rapid shallow breathing (severe) | Touch — The chest rises in short, quick movements.<br>Listen — The breaths are quick and shallow. | elevated respiratory rate |
| slurred speech | Mouth | slurred speech | slurred speech | — | slurred speech |
| stridor | Chest | difficulty drawing breath through a tight throat | rasping breaths | Listen — You hear a high rasp on inhalation.<br>Stethoscope — The rasp is loudest over the upper airway during inspiration. | inspiratory stridor |
| tachyarrhythmia | General | — | — | — | irregular tachycardia |
| tainted blood | General | a metallic taste and a prickling sensation | — | — | unidentified material in the blood sample |
| throbbing pain | Affected part | throbbing pain | — | — | — |
| toxic organ injury | General | — | — | — | tissue damage in a filtering organ |
| tracheal deviation | Chest | — | displaced windpipe (targeted) | Touch — The windpipe sits off to one side. | tracheal deviation with distended neck veins |
| uneven pupils | Eyes | — | unequal pupils (pupil test) | — | unequal pupil diameters |
| unresponsive | General | — | unresponsiveness | — | unresponsive to stimuli |
| unsteady gait | General | — | unsteady gait | — | uneven stride and poor balance |
| ventricular fibrillation | General | — | — | — | disorganized ventricular activity without effective contractions |
| wet cough | Chest | a wet cough | wet cough | Listen — The cough sounds wet.<br>Stethoscope — There is a wet rattle between breaths. | productive cough with fluid |
| wheezing | Chest | wheezing | wheezing (critical) | Listen — You hear wheezing.<br>Stethoscope — You hear a whistle on exhalation. | audible wheeze on auscultation |

## Synthetic

| Symptom | Site | Private wording | Visual wording | Other examination | Instrument wording |
|---|---|---|---|---|---|
| calibration offset | Affected part or chest | — | — | Response — The joint settles slightly off its starting position. | actuator calibration offset detected |
| checksum errors | Affected part or head | — | — | Response — Repeated inputs produce inconsistent responses. | memory checksum errors logged |
| coolant leaking | Affected part or chest | — | coolant leak | Touch — Cold liquid beads along a seam.<br>Listen — A faint hiss escapes the casing. | — |
| dimming optics | Affected part or head | — | flickering optics | Response — The optics dim under load. | — |
| error messages | Affected part or head | repeated processing errors | — | — | — |
| fans at maximum | Affected part or chest | constant fan noise | — | Listen — The fans whine at full speed. | — |
| grinding servos | Affected part or chest | grinding feedback from a joint | — | Touch — A coarse vibration runs through the joint.<br>Listen — A servo grinds as the joint moves. | — |
| hot chassis | Affected part or chest | — | heat shimmer | Touch — The casing is uncomfortably hot. | core temperature critical |
| jerky movement | Affected part or chest | — | jerky movement | Response — Movement catches, then jumps ahead. | — |
| low bus voltage | Affected part or chest | — | — | Response — The mechanism briefly loses power under load. | power bus voltage below nominal |
| low coolant pressure | Affected part or chest | — | — | Response — The cooling pump pulses unevenly. | coolant loop pressure below nominal |
| overheat warnings | Affected part or chest | a rising temperature warning | — | — | — |
| power warnings | Affected part or chest | intermittent power warnings | — | — | — |
| speech glitches | Affected part or head | — | voice distortion | Listen — Speech breaks into distorted syllables. | — |

## Nanite

| Symptom | Site | Private wording | Visual wording | Other examination | Instrument wording |
|---|---|---|---|---|---|
| cohesion warnings | Affected part or surface | a slipping sensation at the surface | — | — | — |
| contaminant warnings | Affected part or chest | a foreign material warning | — | — | — |
| control errors | Affected part or head | delayed feedback from the swarm | — | — | — |
| desynchronised motion | Affected part or head | — | desynchronized movement | Listen — The hum breaks into uneven pulses.<br>Response — Adjacent patches move out of step. | — |
| discoloured swarm | Affected part or chest | — | colour streaks | Touch — Small hard grains interrupt the smooth surface. | — |
| feedstock warnings | Affected part or chest | a low feedstock warning | — | — | — |
| foreign matter | Affected part or chest | — | — | Response — Rigid specks remain in place as the swarm shifts. | foreign matter detected in swarm |
| low bond density | Affected part or surface | — | — | Response — The indentation closes slowly and unevenly. | inter-nanite bond density below nominal |
| orchestrator fault | Affected part or head | — | — | Response — The swarm responds in disconnected waves. | orchestrator module reporting faults |
| refactory stock empty | Affected part or chest | — | — | Response — The surface fails to rebuild after pressure. | refactory feedstock exhausted |
| sloughing nanites | Affected part or surface | — | grey debris | Touch — Fine grey particles come away on contact.<br>Listen — Loose particles rustle across the surface. | — |
| strain warnings | Affected part or surface | strain while holding your shape | — | — | — |
| structural fatigue | Affected part or surface | — | — | Response — The surface reforms, then sags again. | swarm structural fatigue |
| thinning mass | Affected part or chest | — | translucent patches | Touch — The surface yields under light pressure. | — |
| wavering shape | Affected part or surface | — | unstable outline | Touch — The outline shifts beneath your fingers. | — |
