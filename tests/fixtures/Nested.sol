// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.39;

// A mapping inside a mapping. `ratsol verify` proves it against Nested.spec.
contract Nested {
    mapping(address => mapping(address => uint256)) allowance;

    function approve(address spender, uint256 amount) external {
        allowance[msg.sender][spender] = amount;
    }

    function clear(address spender) external {
        allowance[msg.sender][spender] = 0;
    }
}
