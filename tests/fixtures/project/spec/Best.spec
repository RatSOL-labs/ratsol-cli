spec Best {
  function offer(uint256 amount) {
    reverts_if msg.value != 0;
    ensures best == (amount > old(best) ? amount : old(best));
  }

  function best() returns (uint256) {
    reverts_if msg.value != 0;
    ensures result == best;
    ensures best == old(best);
  }
}
