// Specification of Nested.sol: what each function leaves in the entry it writes, and when it reverts.
spec Nested {
  function approve(address spender, uint256 amount) {
    reverts_if msg.value != 0;
    ensures allowance[msg.sender][spender] == amount;
  }

  function clear(address spender) {
    reverts_if msg.value != 0;
    ensures allowance[msg.sender][spender] == 0;
  }
}
