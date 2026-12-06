use rustydream_world::{
    AtomId, ClientEffect, PromptKind, PromptResponse, SoundPlayback, SoundUpdate, World,
    WorldDelta, WorldError,
};

fn effects(world: &mut World) -> Vec<rustydream_world::ClientEffectDelta> {
    world
        .drain_deltas()
        .filter_map(|delta| match delta {
            WorldDelta::ClientEffect(effect) => Some(effect),
            _ => None,
        })
        .collect()
}

#[test]
fn sound_channels_preserve_play_wait_update_stop_state_and_order() {
    let mut world = World::default();
    let session = world.join("alice");
    world.drain_deltas().for_each(drop);
    let first = SoundPlayback {
        resource: "sound/a.ogg".into(),
        channel: 4,
        repeat: true,
        wait: false,
        volume: 80,
    };
    let waiting = SoundPlayback {
        resource: "sound/b.ogg".into(),
        channel: 4,
        repeat: false,
        wait: true,
        volume: 60,
    };
    world.play_sound(session, first.clone()).unwrap();
    world.play_sound(session, waiting.clone()).unwrap();
    world
        .update_sound(
            session,
            4,
            SoundUpdate {
                volume: Some(25),
                ..SoundUpdate::default()
            },
        )
        .unwrap();
    let channel = &world.session_effects(session).unwrap().sound_channels[&4];
    assert_eq!(channel.current.as_ref().unwrap().volume, 25);
    assert_eq!(channel.waiting.iter().collect::<Vec<_>>(), vec![&waiting]);
    world.stop_sound(session, 4).unwrap();
    assert!(!world
        .session_effects(session)
        .unwrap()
        .sound_channels
        .contains_key(&4));

    let deltas = effects(&mut world);
    assert_eq!(
        deltas.iter().map(|d| d.sequence).collect::<Vec<_>>(),
        vec![0, 1, 2, 3]
    );
    assert!(matches!(deltas[0].effect, ClientEffect::SoundPlay(_)));
    assert!(matches!(deltas[1].effect, ClientEffect::SoundPlay(_)));
    assert!(matches!(
        deltas[2].effect,
        ClientEffect::SoundUpdate { channel: 4, .. }
    ));
    assert!(matches!(
        deltas[3].effect,
        ClientEffect::SoundStop { channel: 4 }
    ));
}

#[test]
fn ui_effects_are_targeted_and_prompt_responses_are_correlated() {
    let mut world = World::default();
    let alice = world.join("alice");
    let bob = world.join("bob");
    world.drain_deltas().for_each(drop);
    world
        .browse(alice, "map", Some("<b>station</b>".into()))
        .unwrap();
    world
        .browse_resource(alice, "icons/hud.dmi", "hud.dmi")
        .unwrap();
    world
        .winset(alice, "mainwindow", "is-visible=true")
        .unwrap();
    world.output(Some(bob), "chat", "hello bob").unwrap();
    let prompt = world
        .prompt(
            alice,
            "Name",
            "Choose a name",
            PromptKind::Input {
                default: Some("Alice".into()),
            },
        )
        .unwrap();
    assert!(world
        .session_effects(alice)
        .unwrap()
        .pending_prompts
        .contains_key(&prompt));
    assert_eq!(
        world.resolve_prompt(alice, prompt, PromptResponse::Alert(Some("No".into()))),
        Err(WorldError::PromptResponseMismatch {
            session: alice,
            prompt
        })
    );
    world
        .resolve_prompt(alice, prompt, PromptResponse::Text(Some("Alicia".into())))
        .unwrap();
    assert!(world
        .session_effects(alice)
        .unwrap()
        .pending_prompts
        .is_empty());

    let all = world.drain_deltas().collect::<Vec<_>>();
    assert!(matches!(
        all[3],
        WorldDelta::Output { session: Some(id), .. } if id == bob
    ));
    let targeted = all
        .iter()
        .filter_map(|delta| match delta {
            WorldDelta::ClientEffect(delta) => Some(delta.session),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(targeted, vec![alice, alice, alice, alice, alice]);
}

#[test]
fn screen_images_are_sets_and_atom_removal_cleans_retained_state() {
    let mut world = World::default();
    let session = world.join("alice");
    let atom = world.spawn_atom("/obj/screen", None);
    world.drain_deltas().for_each(drop);
    world.add_screen(session, atom).unwrap();
    world.add_screen(session, atom).unwrap();
    world.add_image(session, atom).unwrap();
    assert_eq!(
        effects(&mut world).len(),
        2,
        "set no-ops do not emit duplicates"
    );
    world.remove_atom(atom).unwrap();
    let state = world.session_effects(session).unwrap();
    assert!(!state.screen.contains(&atom));
    assert!(!state.images.contains(&atom));
    assert_eq!(
        world.add_image(session, AtomId(999)),
        Err(WorldError::UnknownAtom(AtomId(999)))
    );
}

#[test]
fn bounded_effect_queue_rejects_atomically_and_recovers_after_drain() {
    let mut world = World::default();
    let session = world.join("alice");
    world.drain_deltas().for_each(drop);
    world.set_max_pending_effects(1).unwrap();
    world.winset(session, "one", "a=1").unwrap();
    assert_eq!(
        world.browse(session, "blocked", Some("content".into())),
        Err(WorldError::EffectQueueFull { limit: 1 })
    );
    assert!(!world
        .session_effects(session)
        .unwrap()
        .browse_windows
        .contains_key("blocked"));
    world.drain_deltas().for_each(drop);
    world
        .browse(session, "works", Some("content".into()))
        .unwrap();
}

#[test]
fn leaving_cleans_all_retained_client_effect_state() {
    let mut world = World::default();
    let session = world.join("alice");
    world.winset(session, "main", "x=1").unwrap();
    world
        .play_sound(
            session,
            SoundPlayback {
                resource: "sound/a.ogg".into(),
                channel: 1,
                repeat: false,
                wait: false,
                volume: 100,
            },
        )
        .unwrap();
    world.leave(session).unwrap();
    assert!(world.session_effects(session).is_none());
    assert_eq!(
        world.winset(session, "main", "x=2"),
        Err(WorldError::UnknownSession(session))
    );
}
