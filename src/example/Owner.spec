// Specification of src/Owner.sol, checked by ratsol-lean against solc's Yul for the contract.
//
// Each function's clauses say when a call reverts (reverts_if: exactly then) and what holds after a
// call that does not (ensures). Unprefixed state variables in ensures are read after the call,
// old(...) before it. Calls are well-encoded: arguments of the declared types, any caller, any
// msg.value and any storage.
spec Owner {
  // Only the owner sets the owner, and setOwner is not payable.
  function setOwner(address newOwner) {
    reverts_if msg.value != 0 || msg.sender != owner;
    ensures owner == newOwner;
  }

  // The getter of the public variable: it returns the owner and changes nothing.
  function owner() returns (address) {
    reverts_if msg.value != 0;
    ensures result == owner;
    ensures owner == old(owner);
  }
}
