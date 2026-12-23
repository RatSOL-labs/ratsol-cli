// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.39;

// Bug: clear reverts when there is an allowance to clear. `ratsol verify` finds a counterexample,
// which needs a word of the nested mapping.
contract NestedBuggy {
    mapping(address => mapping(address => uint256)) allowance;

    function approve(address spender, uint256 amount) external {
        allowance[msg.sender][spender] = amount;
    }

    function clear(address spender) external {
        require(allowance[msg.sender][spender] == 0);
        allowance[msg.sender][spender] = 0;
    }
}
