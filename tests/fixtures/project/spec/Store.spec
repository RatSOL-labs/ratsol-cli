spec Store {
  function price() returns (uint256) {
    reverts_if msg.value != 0;
    ensures result == price;
  }

  function owner() returns (address) {
    reverts_if msg.value != 0;
    ensures result == owner;
  }

  function gasLeft() returns (uint256) {
    reverts_if msg.value != 0;
  }
}
