// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.39;

// A private and a public constant. `ratsol verify` proves it against Limits.spec.
contract Limits {
    uint256 private constant MIN = 10;
    uint256 public constant MAX = 100;
    uint256 private total;

    function set(uint256 x) external {
        require(x >= MIN && x <= MAX);
        total = x;
    }
}
