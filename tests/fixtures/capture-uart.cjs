'use strict';

// Preload in a dedicated Node process so the firmware's complete simulator
// test runs normally. Observe its TX callback before the harness decodes MIDI.
const { createRequire } = require('node:module');
const { writeFileSync } = require('node:fs');
const { AVRUSART } = createRequire(process.argv[1])('avr8js');
const bytes = [];

Object.defineProperty(AVRUSART.prototype, 'onByteTransmit', {
  set(callback) {
    if (!callback) return; // avr8js initializes this field to null.
    Object.defineProperty(this, 'onByteTransmit', {
      value(byte) {
        bytes.push(byte);
        callback.call(this, byte);
      },
    });
  },
});

process.on('exit', code => {
  if (code === 0) writeFileSync(process.env.BRIDGE_UART_CAPTURE, Buffer.from(bytes));
});
