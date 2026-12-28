// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.39;

/// `ratsol spec new` lists what a contract inherits.
contract Base {
    uint256 public total;
}

contract Inherits is Base {
    function add(uint256 amount) external {
        total += amount;
    }
}
