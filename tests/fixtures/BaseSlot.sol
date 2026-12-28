// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.39;

// A storage base slot is outside the supported subset: `ratsol verify` reports UNSUPPORTED.
contract BaseSlot layout at 100 {
    uint256 public total;
}
