// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.39;

// Inheritance is outside the supported subset: `ratsol verify` reports UNSUPPORTED.
contract Base {
    uint256 public total;
}

contract Inherits is Base {
    function add(uint256 amount) external {
        total += amount;
    }
}
