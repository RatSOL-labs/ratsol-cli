// Specification of the contracts in Interval.sol; the tests put each contract's name in it.
spec Interval {
  invariant low <= high;

  function raise(uint256 x) {
    reverts_if msg.value != 0;
    ensures low == old(low);
    ensures high == (x > old(high) ? x : old(high));
  }
}
