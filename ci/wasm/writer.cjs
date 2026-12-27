'use strict';

const { workerData: { data, state } } = require('node:worker_threads');

// Every intermediate value fits in twelve bits, so high bits cannot cause a rejection.
for (let i = 0; i < 100000000 && !Atomics.load(state, 1); i++) {
  data[0] = i & 15;
  data[1] = i & 255;
  if (i === 0) {
    Atomics.store(state, 0, 1);
    Atomics.notify(state, 0);
  }
}
if (!Atomics.load(state, 1)) throw new Error('writer ended before the reader');
