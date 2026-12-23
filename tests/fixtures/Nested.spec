// Specification of Nested.sol. The language cannot name an entry of a mapping inside a mapping, so
// it says when each function reverts.
spec Nested {
  function approve(address spender, uint256 amount) {
    reverts_if msg.value != 0;
  }

  function clear(address spender) {
    reverts_if msg.value != 0;
  }
}
