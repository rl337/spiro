import assert from 'node:assert/strict';

// Same explicit story-event contract used by the Rust/Python acceptance suites.
export function assert_story_events(actual, expected) {
  assert.deepEqual(actual, expected);
}
