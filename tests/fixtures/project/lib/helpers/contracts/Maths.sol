// SPDX-License-Identifier: Apache-2.0
pragma solidity ^0.8.20;

library Maths {
    function max(uint256 a, uint256 b) internal pure returns (uint256) {
        return a > b ? a : b;
    }
}
