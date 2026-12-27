use super::{plan::World, route::*};

/// A number written down brings the same factory back.
#[test]
fn a_number_is_always_the_same_factory() {
    for (number, journey, event, people) in [
        (0, Journey::Gates, Event::None, [3856, 4956, 13903]),
        (3, Journey::Canyon, Event::None, [4668, 5768, 14911]),
        (5, Journey::Spire, Event::None, [4798, 5898, 13729]),
        (172, Journey::Wheel, Event::Giant, [4045, 5146, 14023]),
        (4_018_044_090, Journey::Canyon, Event::None, [3371, 4471, 13878]),
    ] {
        let traits = Traits::new(number);
        let path = fly_through(&traits);
        let w = World::new(traits, &path);
        assert_eq!((w.traits.journey, w.traits.event), (journey, event), "{number}");
        assert_eq!([w.local, w.fixed, w.agents.len() / 4 - w.fixed], people, "{number}");
    }
}
