// Specification of Limits.sol. It gives the value of each constant, since it cannot name one.
spec Limits {
  function set(uint256 x) {
    reverts_if msg.value != 0;
    reverts_if x < 10;
    reverts_if x > 100;
    ensures total == x;
  }

  function MAX() returns (uint256) {
    reverts_if msg.value != 0;
    ensures result == 100;
  }
}
